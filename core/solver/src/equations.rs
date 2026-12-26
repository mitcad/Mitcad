// SPDX-License-Identifier: MIT
//! Residual equations. Each equation is one scalar residual over a small set
//! of unknowns (its local variables), written generically over [`Scalar`] so
//! that the Jacobian comes from forward-mode differentiation.
//!
//! Residuals are lengths in millimetres. Direction-only residuals (unit
//! vectors, angles) are multiplied by the sketch size `scale` so that one
//! tolerance fits all.

use std::sync::Arc;

use crate::scalar::{Scalar, V2, wrap_angle};
use crate::spline::{CurveEval, SplineBasis};

/// Local indices of a point's x and y.
pub(crate) type P = [usize; 2];

/// A radius: a scalar unknown or the distance between two points.
#[derive(Clone, Debug)]
pub(crate) enum Rad {
    Param(usize),
    Dist(P, P),
}

/// Spline parameter: fixed or a local unknown.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TParam {
    Const(f64),
    Var(usize),
}

#[derive(Clone, Debug)]
pub(crate) enum SplineEq {
    /// `(p - C(t))[axis]`
    Coord { p: P, axis: usize },
    /// `C''(t)[axis]`
    Second { axis: usize },
    /// `C(t)` on the line `a b`.
    OnLine { a: P, b: P },
    /// `C'(t)` parallel to the line `a b`.
    TanLine { a: P, b: P },
    /// `C(t)` on the circle.
    OnCircle { c: P, r: Rad },
    /// `C'(t)` perpendicular to the radius at `C(t)`.
    TanCircle { c: P },
    /// `(C^(order)(lo) - C^(order)(hi))[axis]` over the parameter range
    /// `[lo, hi]` (`t` unused): a closed spline's periodic end condition
    /// (mitcad#783). Its control points are all of the spline's.
    Periodic { order: usize, axis: usize },
    /// `C'(t)[axis] - value`: a fit point's own tangent (mitcad#2627).
    First { axis: usize, value: f64 },
    /// `|C'(t)| - value`: the length of a fit point's own tangent where a
    /// tangency takes its direction (mitcad#2627).
    Speed { value: f64 },
    /// `C'(t)[axis] - x[d]`: a fit point's free tangent (mitcad#3619).
    FirstVar { axis: usize, d: usize },
    // Perpendicular to a spline (mitcad#3902).
    /// `unit(b - a) . unit(C'(t)) * scale`: the line `a b` across the
    /// spline's tangent at `t`.
    PerpLine { a: P, b: P },
}

// Tangent handles of fitted splines (mitcad#3619).
/// A vector by its local unknowns: from one point to another, or a free
/// tangent's unknowns times a factor (a handle from its fit point to its
/// tip).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Arrow {
    Between(P, P),
    Scaled(P, f64),
}

fn arrow<T: Scalar>(x: &[T], a: Arrow) -> V2<T> {
    match a {
        Arrow::Between(p, q) => pt(x, q).sub(pt(x, p)),
        Arrow::Scaled(d, k) => pt(x, d).mulf(k),
    }
}

/// Signed curvature of a curve at one of its end points, for the
/// parametrization that starts there and runs into the curve.
#[derive(Clone, Debug)]
pub(crate) enum CurvTerm {
    /// A line.
    Zero,
    /// An arc with centre `c` and radius `|s - c|`; `sign` is +1 at the start
    /// (counter-clockwise into the arc) and -1 at the end.
    Arc { c: P, s: P, sign: f64 },
    /// A spline at parameter `t` (an end of its range); `sign` is +1 at the
    /// start and -1 at the end.
    Spline {
        basis: Arc<SplineBasis>,
        ctrl: Vec<P>,
        t: f64,
        sign: f64,
    },
    /// An elliptical arc (centre `c`, major axis end `a`, minor radius `b`)
    /// at its parameter `t` (an end's); `sign` is +1 at the start
    /// (counter-clockwise into the arc) and -1 at the end.
    Ellipse {
        c: P,
        a: P,
        b: usize,
        t: usize,
        sign: f64,
    },
}

/// The derivative `E'(t)` of the ellipse with centre `c`, major axis end
/// `a` and minor radius `b`, `E(t) = c + A cos t + B sin t` with `A = a - c`
/// and `B` the left perpendicular of `A` scaled to `b`.
fn ellipse_d1<T: Scalar>(x: &[T], c: P, a: P, b: usize, t: usize) -> V2<T> {
    let av = pt(x, a).sub(pt(x, c));
    let ratio = x[b] / av.norm();
    let tv = x[t];
    av.mul(-tv.sin()).add(av.perp().mul(ratio * tv.cos()))
}

impl CurvTerm {
    fn eval<T: Scalar>(&self, x: &[T]) -> T {
        match self {
            CurvTerm::Zero => T::cst(0.0),
            CurvTerm::Arc { c, s, sign } => T::cst(*sign) / pt(x, *s).sub(pt(x, *c)).norm(),
            CurvTerm::Spline {
                basis,
                ctrl,
                t,
                sign,
            } => {
                let cp: Vec<V2<T>> = ctrl.iter().map(|p| pt(x, *p)).collect();
                let e = basis.eval(&cp, T::cst(*t), 2);
                let n = e.d1.norm();
                e.d1.cross(e.d2).mulf(*sign) / (n * n * n)
            }
            CurvTerm::Ellipse { c, a, b, t, sign } => {
                // E' x E'' = A x B = |A| b for every t.
                let d1 = ellipse_d1(x, *c, *a, *b, *t);
                let n = d1.norm();
                let ab = pt(x, *a).sub(pt(x, *c)).norm() * x[*b];
                ab.mulf(*sign) / (n * n * n)
            }
        }
    }
}

/// How an equal spacing measures the offset between two anchors.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Interval {
    /// Along a sketch axis (signed).
    Axis(usize),
    /// Along the direction of the line `a b` (signed).
    Along(P, P),
    /// The distance.
    Distance,
}

#[derive(Clone, Debug)]
pub(crate) enum EqKind {
    /// `x[a] - x[b] - side * value`
    Diff { a: usize, b: usize, side: f64 },
    /// `x[a] - value`
    Fixed { a: usize },
    /// `2 x[m] - x[a] - x[b]`
    Mid { m: usize, a: usize, b: usize },
    /// `|q - p| - value`
    Distance { p: P, q: P },
    /// Signed distance of `p` from the line `a b` (positive on the left)
    /// minus `side * value`.
    PointLine { p: P, a: P, b: P, side: f64 },
    /// Signed distance of the centre `c` from the line `a b` minus
    /// `side * (near * r + value)`: the gap between the circle and the
    /// line, `near` +1 from the circle's near side and -1 from its far side
    /// (mitcad#2451).
    CircleLine {
        c: P,
        r: Rad,
        a: P,
        b: P,
        side: f64,
        near: f64,
    },
    /// `r_b - r_a - side * value`: the gap between two concentric circles.
    RadGap { a: Rad, b: Rad, side: f64 },
    /// The gap between two circles at their nearest sides minus `value`
    /// (mitcad#1540): outside each other (`inside == 0`) `|c2 - c1| + f1 *
    /// r1 + f2 * r2`, each `f` -1 from that circle's near side and +1 from
    /// its far side (mitcad#2451); one in the other `inside * (r1 - r2) -
    /// |c2 - c1|`, `inside` +1 when the first holds the second and -1 the
    /// other way round.
    CircleGap {
        c1: P,
        r1: Rad,
        c2: P,
        r2: Rad,
        inside: f64,
        f1: f64,
        f2: f64,
    },
    /// `side * |p - c| - near * r - value`: the gap between a circle and a
    /// point, `side` +1 for a point outside it and -1 for one inside
    /// (mitcad#1540), `near` the same as `side` from the circle's nearest
    /// side and -1 from its far side, `|p - c| + r` (mitcad#2451).
    CirclePointGap {
        c: P,
        r: Rad,
        p: P,
        side: f64,
        near: f64,
    },
    /// Signed distance of the midpoint of `b1 b2` from the line `a1 a2`
    /// minus `side * value`.
    LineLine {
        a1: P,
        a2: P,
        b1: P,
        b2: P,
        side: f64,
    },
    /// `unit(a2 - a1) x (b2 - b1)`
    Parallel { a1: P, a2: P, b1: P, b2: P },
    /// `unit(a2 - a1) . (b2 - b1)`
    Perpendicular { a1: P, a2: P, b1: P, b2: P },
    /// `unit(a2 - a1) x unit(b2 - b1) * scale`
    DirParallel { a1: P, a2: P, b1: P, b2: P },
    /// `unit(a2 - a1) . unit(b2 - b1) * scale`
    DirPerp { a1: P, a2: P, b1: P, b2: P },
    /// `unit(E'(t)) x unit(l2 - l1) * scale` for the ellipse with centre
    /// `c`, major axis end `a` and minor radius `b` (a spline's leg along
    /// an elliptical arc's end).
    DirEllipse {
        c: P,
        a: P,
        b: usize,
        t: usize,
        l1: P,
        l2: P,
    },
    /// `unit(E'(t)) . unit(l2 - l1) * scale` for the ellipse as in
    /// [`EqKind::DirEllipse`]: a circular arc's radius from its centre `l1`
    /// to the join `l2` across the elliptical arc's tangent there, the arc
    /// tangent to it (mitcad#3233).
    DirEllipsePerp {
        c: P,
        a: P,
        b: usize,
        t: usize,
        l1: P,
        l2: P,
    },
    /// `|a2 - a1| - |b2 - b1|`
    EqualLength { a1: P, a2: P, b1: P, b2: P },
    /// `r_a - r_b`
    RadDiff { a: Rad, b: Rad },
    /// `factor * r - value`
    Radius { r: Rad, factor: f64 },
    /// `|p - c| - r`
    OnCircle { p: P, c: P, r: Rad },
    /// Oriented angle from `a2 - a1` to `flip (b2 - b1)` minus
    /// `sigma * value`, wrapped, times `scale`.
    Angle {
        a1: P,
        a2: P,
        b1: P,
        b2: P,
        flip: f64,
        sigma: f64,
    },
    /// Point `m` at the midpoint of the arc `c s e` (counter-clockwise).
    ArcMid { m: P, c: P, s: P, e: P, axis: usize },
    /// Arc length minus `value`.
    ArcLen { c: P, s: P, e: P },
    /// The arc's sweep (counter-clockwise from `s` to `e`) minus `value`,
    /// wrapped, times `scale` (mitcad#3389).
    ArcSweep { c: P, s: P, e: P },
    /// Midpoint of `p q` on the line `a b`.
    SymMid { p: P, q: P, a: P, b: P },
    /// `p q` perpendicular to the line `a b`.
    SymPerp { p: P, q: P, a: P, b: P },
    /// The direction from `c` to `e` is the mirror image (about the line
    /// `a b`) of the direction from `rc` to `rp`: the angle between them
    /// times the mirrored radius, so the opposite direction is no solution
    /// (mitcad#3491).
    MirrorDir {
        c: P,
        e: P,
        rc: P,
        rp: P,
        a: P,
        b: P,
    },
    /// Signed distance of the centre from the line minus `side * r`.
    TanLineCircle { a: P, b: P, c: P, r: Rad, side: f64 },
    /// Line `a b` perpendicular to the radius at the contact point `e`.
    TanLineAt { a: P, b: P, e: P, c: P },
    /// External (`internal == 0`): `|c2 - c1| - (r1 + r2)`; internal:
    /// `|c2 - c1| - internal * (r1 - r2)`.
    TanCircles {
        c1: P,
        r1: Rad,
        c2: P,
        r2: Rad,
        internal: f64,
    },
    /// Centres collinear with the contact point `e`.
    TanCirclesAt { e: P, c1: P, c2: P },
    /// An ellipse (centre `c`, major axis end `a`, minor radius `b`)
    /// touching the circle about `centre` with radius `r` at the ellipse's
    /// parameter `t` (mitcad#3235): `|E(t) - centre| - r`, the contact on
    /// the circle, or with `tangent` `unit(E'(t)) . (E(t) - centre)`, the
    /// circle's radius there square to the ellipse.
    TanEllipseCircle {
        c: P,
        a: P,
        b: usize,
        t: usize,
        centre: P,
        r: Rad,
        tangent: bool,
    },
    /// The ellipse's normal at the contact point `e` (on both curves)
    /// through the circle's centre `centre` (mitcad#3235):
    /// `unit(n) x (e - centre)`, `n` the gradient of the ellipse's implicit
    /// equation at `e`.
    TanEllipseAt {
        e: P,
        c: P,
        a: P,
        b: usize,
        centre: P,
    },
    /// The point `E(t)` of the ellipse (centre `c`, major axis end `a`,
    /// minor radius `b`) on the line `l1 l2`: its signed distance from the
    /// line, a line touching a full ellipse at the ellipse's contact
    /// parameter `t` (mitcad#4623; [`EqKind::DirEllipse`] holds the line
    /// along the ellipse there).
    EllipseOnLine {
        c: P,
        a: P,
        b: usize,
        t: usize,
        l1: P,
        l2: P,
    },
    /// The line `l1 l2` square to the ellipse's normal at the contact
    /// point `e`, on both curves (mitcad#4623): `unit(n) . unit(l2 - l1) *
    /// scale`, `n` the gradient of the ellipse's implicit equation as in
    /// [`EqKind::TanEllipseAt`].
    TanEllipseLineAt {
        e: P,
        c: P,
        a: P,
        b: usize,
        l1: P,
        l2: P,
    },
    /// `(p - E(t))[axis]` for the ellipse with centre `c`, major axis end
    /// `a` and minor radius `b`.
    Ellipse {
        p: P,
        c: P,
        a: P,
        b: usize,
        t: usize,
        axis: usize,
    },
    /// Curvature continuity at a join: the curvatures of both curves (each
    /// parametrized from the join into the curve) cancel. Times `scale^2`.
    Curvature { a: CurvTerm, b: CurvTerm },
    /// Equations through a spline. `ctrl[i]` is control point `first + i`.
    Spline {
        basis: Arc<SplineBasis>,
        first: usize,
        ctrl: Vec<P>,
        t: TParam,
        what: SplineEq,
    },
    /// `x[b] - x[a] - by` (a translated copy, per axis).
    Shift { a: usize, b: usize, by: f64 },
    /// `(q - c - R (p - c))[axis]` with `R` the rotation by the angle of
    /// `(cos, sin)` (a turned copy).
    Turned {
        c: P,
        p: P,
        q: P,
        cos: f64,
        sin: f64,
        axis: usize,
    },
    /// `unit(b - cb) x R (a - ca)`: the direction from `cb` to `b` is that
    /// from `ca` to `a` turned by the angle of `(cos, sin)`.
    TurnedDir {
        ca: P,
        a: P,
        cb: P,
        b: P,
        cos: f64,
        sin: f64,
    },
    // Equal spacing (mitcad#221). An anchor is the middle of its two points
    // (the same point twice for a point).
    /// `interval(b - a) - interval(c - b)`: successive intervals equal.
    EqualSpacing {
        a: [P; 2],
        b: [P; 2],
        c: [P; 2],
        how: Interval,
    },
    /// `interval(b - a) - side * value`: the common spacing.
    Spacing {
        a: [P; 2],
        b: [P; 2],
        how: Interval,
        side: f64,
    },
    // Perpendicular circles and arcs (mitcad#2114).
    /// `|c2 - c1| - sqrt(r1^2 + r2^2)`: the circles cross at right angles
    /// (`|c1 c2|^2 = r1^2 + r2^2`), written as a length so that it is held
    /// to the same tolerance as the other rows.
    PerpCircles { c1: P, r1: Rad, c2: P, r2: Rad },
    // Points on offsets of curves (mitcad#2278).
    /// `(p - S(t) - left n(t))[axis]`: the point on the offset of the curve
    /// `src` by `left` along its unit left normal `n`.
    OnOffset {
        p: P,
        src: OffsetSrc,
        t: OffsetT,
        left: f64,
        axis: usize,
    },
    /// `(p - corner - |a.2| unit((1 - x[s]) a.2 n_a + x[s] b.2 n_b))[axis]`:
    /// the point on a round corner of an offset, between the offset
    /// directions of the curves `a.0` (at `a.1`) and `b.0` (at `b.1`).
    OnOffsetCorner {
        p: P,
        corner: P,
        a: (OffsetSrc, OffsetT, f64),
        b: (OffsetSrc, OffsetT, f64),
        s: usize,
        axis: usize,
    },
    // Radial rows of sketch circular patterns (mitcad#2693).
    /// `(q - c - R (p - c) - distance R unit(mean(m) - c))[axis]` with `R`
    /// the rotation by the angle of `(cos, sin)`: a copy turned about `c`
    /// and moved outward along the direction to the middle of `m`.
    MovedOut {
        c: P,
        p: P,
        q: P,
        m: Vec<P>,
        cos: f64,
        sin: f64,
        distance: f64,
        axis: usize,
    },
    /// `(q - q0 - R (p - p0))[axis]`: the vector from `q0` to `q` is that
    /// from `p0` to `p` turned by the angle of `(cos, sin)`.
    TurnedVec {
        p0: P,
        p: P,
        q0: P,
        q: P,
        cos: f64,
        sin: f64,
        axis: usize,
    },
    // Tangent handles of fitted splines (mitcad#3619).
    /// `a[axis]`: a handle level (y) or plumb (x).
    ArrowAxis { a: Arrow, axis: usize },
    /// `unit(a) x b`: `b` along `a`.
    ArrowParallel { a: Arrow, b: Arrow },
    /// `unit(a) . b`: `b` across `a`.
    ArrowPerp { a: Arrow, b: Arrow },
    /// `|a| - |b|`
    ArrowEqual { a: Arrow, b: Arrow },
    /// `|a| - value`
    ArrowLength { a: Arrow },
    /// Oriented angle from `a` to `flip b` minus `sigma * value`, wrapped,
    /// times `scale`, as [`EqKind::Angle`].
    ArrowAngle {
        a: Arrow,
        b: Arrow,
        flip: f64,
        sigma: f64,
    },
    /// `(p - from - a)[axis]`: `p` at the end of the arrow from `from`
    /// (mitcad#6707).
    ArrowTip {
        p: P,
        from: P,
        a: Arrow,
        axis: usize,
    },
    // Guided copies and size increments of sketch patterns (mitcad#3525).
    /// `(b - a - by) x dir`: `b` is `a` moved by `by` and then along the
    /// unit vector `dir`.
    Slid {
        a: P,
        b: P,
        by: [f64; 2],
        dir: [f64; 2],
    },
    /// `r_b - r_a - by`: the radius of `b` is that of `a` plus `by`.
    RadStep { a: Rad, b: Rad, by: f64 },
    // Circles tangent to offsets of curves (mitcad#3847).
    /// `(c - S(t) - (left + side r) n(t))[axis]`: the centre `c` of a
    /// circle of radius `r` on the offset of the curve `src` by `left +
    /// side r`, so that the circle touches the offset by `left`.
    TangentOffset {
        c: P,
        r: Rad,
        src: OffsetSrc,
        t: OffsetT,
        left: f64,
        side: f64,
        axis: usize,
    },
    // Perpendicular to the offset of a curve (mitcad#3902).
    /// With `normal`: `unit(b - a) x n(t) * scale`, the line `a b` along
    /// the unit left normal `n` of `src` at `t`, so across the tangent of
    /// the curve and of each of its offsets there; else the signed
    /// distance of the offset point `S(t) + left n(t)` from the line.
    OffsetLine {
        a: P,
        b: P,
        src: OffsetSrc,
        t: OffsetT,
        left: f64,
        normal: bool,
    },
}

// The side of a tangent's contact (mitcad#6145).
impl EqKind {
    /// Whether the equation is a tangency met on either side of its line or
    /// curve, which a dimension change keeps on the side it is on: `None`
    /// when it is not (a tangency with a `side` of its own is not either),
    /// `Some(true)` for a circle or arc touching a spline or an ellipse,
    /// `Some(false)` for a line touching a circle or arc at a point on
    /// both, a spline or an ellipse, and for two circles or arcs touching
    /// at a point on both (mitcad#6247).
    pub fn contact_strict(&self) -> Option<bool> {
        match self {
            EqKind::TanLineAt { .. }
            | EqKind::TanCirclesAt { .. }
            | EqKind::EllipseOnLine { .. }
            | EqKind::Spline {
                what: SplineEq::TanLine { .. },
                ..
            } => Some(false),
            EqKind::TanEllipseCircle { tangent: true, .. }
            | EqKind::Spline {
                what: SplineEq::TanCircle { .. },
                ..
            } => Some(true),
            _ => None,
        }
    }

    /// The side the contact of a [`EqKind::contact_strict`] tangency is on
    /// at `x`: 1 or -1 where the tangency holds, 0 without one. For a
    /// circle or arc the side of the line or curve its centre is on, left
    /// 1; for a line touching a spline or an ellipse whether it runs along
    /// the curve or against it, which tells an ellipse's two sides apart;
    /// for two circles or arcs 1 with both centres on the same side of the
    /// contact (one inside the other), -1 with the contact between them.
    pub fn contact_side(&self, x: &[f64]) -> f64 {
        match self {
            EqKind::TanLineAt { a, b, e, c } => {
                let c = pt(x, *c);
                let r = pt(x, *e).sub(c).norm();
                if r > 0.0 {
                    sdist(c, pt(x, *a), pt(x, *b)) / r
                } else {
                    0.0
                }
            }
            EqKind::TanCirclesAt { e, c1, c2 } => {
                let e = pt(x, *e);
                let (to1, to2) = (pt(x, *c1).sub(e), pt(x, *c2).sub(e));
                to1.unit().dot(to2.unit())
            }
            EqKind::EllipseOnLine { c, a, b, t, l1, l2 } => ellipse_d1(x, *c, *a, *b, *t)
                .unit()
                .dot(pt(x, *l2).sub(pt(x, *l1)).unit()),
            EqKind::TanEllipseCircle {
                c, a, b, t, centre, ..
            } => {
                let cv = pt(x, *c);
                let av = pt(x, *a).sub(cv);
                let bv = av.perp().mulf(x[*b] / av.norm());
                let at = cv.add(av.mulf(x[*t].cos())).add(bv.mulf(x[*t].sin()));
                ellipse_d1(x, *c, *a, *b, *t)
                    .unit()
                    .cross(pt(x, *centre).sub(at).unit())
            }
            EqKind::Spline {
                basis,
                first,
                ctrl,
                t,
                what,
            } => {
                let mut cp = vec![V2::new(0.0, 0.0); basis.n_ctrl()];
                for (i, p) in ctrl.iter().enumerate() {
                    cp[first + i] = pt(x, *p);
                }
                let t = match *t {
                    TParam::Const(v) => v,
                    TParam::Var(i) => x[i],
                };
                let at = basis.eval(&cp, t, 1);
                match what {
                    SplineEq::TanLine { a, b } => at.d1.unit().dot(pt(x, *b).sub(pt(x, *a)).unit()),
                    SplineEq::TanCircle { c } => at.d1.unit().cross(pt(x, *c).sub(at.p).unit()),
                    _ => 0.0,
                }
            }
            _ => 0.0,
        }
    }
}

// The other places of a contact at a curve parameter (mitcad#6247).
/// A circle or arc touching a spline or an ellipse at a contact parameter.
struct RoundContact<'a> {
    /// The curve's point and derivatives at a parameter.
    at: Box<dyn Fn(f64) -> CurveEval<V2<f64>> + 'a>,
    centre: V2<f64>,
    /// The contact parameter: its local unknown and its value.
    var: usize,
    t: f64,
    /// The parameters to look at (once round an ellipse) and in how many
    /// samples.
    range: (f64, f64),
    samples: usize,
}

/// Another place where a circle or arc comes to touch its curve
/// ([`EqKind::other_contact`]).
pub(crate) struct OtherContact {
    /// The local unknown of the contact parameter, and its value there.
    pub var: usize,
    pub t: f64,
    /// How far the circle is from touching the curve there.
    pub gap: f64,
}

impl EqKind {
    fn round_contact<'a>(&'a self, x: &'a [f64]) -> Option<RoundContact<'a>> {
        match self {
            EqKind::Spline {
                basis,
                first,
                ctrl,
                t: TParam::Var(var),
                what: SplineEq::TanCircle { c },
            } => {
                let mut cp = vec![V2::new(0.0, 0.0); basis.n_ctrl()];
                for (i, p) in ctrl.iter().enumerate() {
                    cp[first + i] = pt(x, *p);
                }
                Some(RoundContact {
                    at: Box::new(move |t: f64| basis.eval(&cp, t, 2)),
                    centre: pt(x, *c),
                    var: *var,
                    t: x[*var],
                    range: basis.domain(),
                    samples: 32 * basis.n_ctrl(),
                })
            }
            EqKind::TanEllipseCircle {
                c,
                a,
                b,
                t: var,
                centre,
                tangent: true,
                ..
            } => {
                let cv = pt(x, *c);
                let av = pt(x, *a).sub(cv);
                let bv = av.perp().mulf(x[*b] / av.norm());
                let t = x[*var];
                Some(RoundContact {
                    at: Box::new(move |t: f64| {
                        let out = av.mulf(t.cos()).add(bv.mulf(t.sin()));
                        CurveEval {
                            p: cv.add(out),
                            d1: bv.mulf(t.cos()).sub(av.mulf(t.sin())),
                            d2: out.mulf(-1.0),
                        }
                    }),
                    centre: pt(x, *centre),
                    var: *var,
                    t,
                    range: (t - std::f64::consts::PI, t + std::f64::consts::PI),
                    samples: 720,
                })
            }
            _ => None,
        }
    }

    /// Whether the contact of a circle or arc with its spline or ellipse is
    /// where the curve is nearest the centre (it runs outside the circle on
    /// both sides of the contact), not farthest from it (inside).
    pub fn contact_nearest(&self, x: &[f64]) -> bool {
        self.round_contact(x).is_none_or(|k| {
            let at = (k.at)(k.t);
            at.d2.dot(at.p.sub(k.centre)) + at.d1.dot(at.d1) >= 0.0
        })
    }

    /// Where else the circle or arc touching a spline or an ellipse at `x`
    /// comes to touch it: of the other points of the curve whose normal
    /// goes through the centre, with the centre on the side `side` of the
    /// curve and the curve nearest the centre there (`nearest`, else
    /// farthest from it), the one the circle is nearest to touching. `None`
    /// without one. A circle that moves into a valley of its curve too
    /// tight for it comes to touch the valley's other side so.
    pub fn other_contact(&self, x: &[f64], side: f64, nearest: bool) -> Option<OtherContact> {
        let k = self.round_contact(x)?;
        let radius = (k.at)(k.t).p.sub(k.centre).norm();
        let sign = if nearest { 1.0 } else { -1.0 };
        // Half the rate of the squared distance from the centre: it rises
        // through zero where the curve is nearest.
        let rate = |t: f64| {
            let at = (k.at)(t);
            sign * at.d1.dot(at.p.sub(k.centre))
        };
        let (lo, hi) = k.range;
        let step = (hi - lo) / k.samples as f64;
        let mut best: Option<OtherContact> = None;
        let mut before = (lo, rate(lo));
        for i in 1..=k.samples {
            let t = lo + step * i as f64;
            let now = (t, rate(t));
            if before.1 < 0.0 && now.1 >= 0.0 {
                let (mut l, mut h) = (before.0, now.0);
                for _ in 0..60 {
                    let m = 0.5 * (l + h);
                    if rate(m) < 0.0 { l = m } else { h = m }
                }
                let t = 0.5 * (l + h);
                let at = (k.at)(t);
                let to = k.centre.sub(at.p);
                let gap = (to.norm() - radius).abs();
                if (t - k.t).abs() > step
                    && at.d1.cross(to) * side > 0.0
                    && best.as_ref().is_none_or(|b| gap < b.gap)
                {
                    best = Some(OtherContact { var: k.var, t, gap });
                }
            }
            before = now;
        }
        best
    }
}

// Points on offsets of curves (mitcad#2278).
/// A curve an offset is taken of, by its local unknowns.
#[derive(Clone, Debug)]
pub(crate) enum OffsetSrc {
    /// `a + t (b - a)`.
    Line { a: P, b: P },
    /// A circle or an arc: `c + r (cos t, sin t)`, counter-clockwise.
    Round { c: P, r: Rad },
    /// `c + A cos t + B sin t` as [`EqKind::Ellipse`].
    Ellipse { c: P, a: P, b: usize },
    Spline {
        basis: Arc<SplineBasis>,
        ctrl: Vec<P>,
    },
}

/// The parameter of a point on an [`OffsetSrc`].
#[derive(Clone, Copy, Debug)]
pub(crate) enum OffsetT {
    Const(f64),
    Var(usize),
    /// At the point (an end of the curve): a round's end, whose angle is
    /// the direction from the centre; a line's end.
    At(P),
}

/// The point of `src` at `t` and the curve's unit left normal there.
fn offset_frame<T: Scalar>(x: &[T], src: &OffsetSrc, t: OffsetT) -> (V2<T>, V2<T>) {
    let value = |t: OffsetT| match t {
        OffsetT::Const(v) => T::cst(v),
        OffsetT::Var(i) => x[i],
        OffsetT::At(_) => T::cst(0.0),
    };
    match src {
        OffsetSrc::Line { a, b } => {
            let (a, b) = (pt(x, *a), pt(x, *b));
            let d = b.sub(a);
            let at = match t {
                OffsetT::At(p) => pt(x, p),
                _ => a.add(d.mul(value(t))),
            };
            (at, d.unit().perp())
        }
        OffsetSrc::Round { c, r } => {
            let c = pt(x, *c);
            let dir = match t {
                OffsetT::At(p) => pt(x, p).sub(c).unit(),
                _ => {
                    let a = value(t);
                    V2::new(a.cos(), a.sin())
                }
            };
            // The left of a counter-clockwise circle is its centre's side.
            (c.add(dir.mul(rad(x, r))), dir.mulf(-1.0))
        }
        OffsetSrc::Ellipse { c, a, b } => {
            // An ellipse's point is by its parameter (an unknown or a
            // constant), never `At`.
            let cv = pt(x, *c);
            let av = pt(x, *a).sub(cv);
            let bv = av.perp().mul(x[*b] / av.norm());
            let tt = value(t);
            let at = cv.add(av.mul(tt.cos())).add(bv.mul(tt.sin()));
            let d1 = av.mul(-tt.sin()).add(bv.mul(tt.cos()));
            (at, d1.unit().perp())
        }
        OffsetSrc::Spline { basis, ctrl } => {
            let cp: Vec<V2<T>> = ctrl.iter().map(|p| pt(x, *p)).collect();
            let tt = value(t);
            // Past an end the curve runs on straight along its end tangent,
            // as a sharp offset's does (mitcad#5533): `S(end) + (t - end)
            // S'(end)`, its normal the end's.
            let (lo, hi) = basis.domain();
            let end = if tt.val() > hi {
                Some(hi)
            } else if tt.val() < lo {
                Some(lo)
            } else {
                None
            };
            match end {
                None => {
                    let e = basis.eval(&cp, tt, 1);
                    (e.p, e.d1.unit().perp())
                }
                Some(end) => {
                    let e = basis.eval(&cp, T::cst(end), 1);
                    (e.p.add(e.d1.mul(tt - T::cst(end))), e.d1.unit().perp())
                }
            }
        }
    }
}

fn pt<T: Scalar>(x: &[T], p: P) -> V2<T> {
    V2::new(x[p[0]], x[p[1]])
}

/// The middle of an anchor's two points.
fn anchor<T: Scalar>(x: &[T], a: [P; 2]) -> V2<T> {
    pt(x, a[0]).add(pt(x, a[1])).mulf(0.5)
}

/// The offset from anchor `a` to `b` as an equal spacing measures it.
fn interval<T: Scalar>(x: &[T], a: [P; 2], b: [P; 2], how: Interval) -> T {
    let d = anchor(x, b).sub(anchor(x, a));
    match how {
        Interval::Axis(axis) => d.get(axis),
        Interval::Along(p, q) => {
            // The line is a reference: its direction is a constant for the
            // derivatives, so a spacing moves its anchors along it and never
            // turns it (it follows when other constraints turn the line).
            // With the line's own derivatives a step would rather turn it
            // (far anchors give it a long lever) than move the anchors,
            // and fixed lines would drag the anchors across on the way.
            let dir = pt(x, q).sub(pt(x, p));
            d.dot(V2::new(T::cst(dir.x.val()), T::cst(dir.y.val())).unit())
        }
        Interval::Distance => d.norm(),
    }
}

fn rad<T: Scalar>(x: &[T], r: &Rad) -> T {
    match r {
        Rad::Param(i) => x[*i],
        Rad::Dist(c, s) => pt(x, *s).sub(pt(x, *c)).norm(),
    }
}

/// Signed distance of `p` from the line through `a` and `b`.
fn sdist<T: Scalar>(p: V2<T>, a: V2<T>, b: V2<T>) -> T {
    b.sub(a).unit().cross(p.sub(a))
}

/// Adds the constant `shift` to a scalar without changing its derivatives.
fn shifted<T: Scalar>(v: T, target: f64) -> T {
    v - T::cst(v.val()) + T::cst(target)
}

impl EqKind {
    /// Residual for local variables `x`, target `value` and sketch `scale`.
    pub fn residual<T: Scalar>(&self, x: &[T], value: f64, scale: f64) -> T {
        use EqKind::*;
        match self {
            Diff { a, b, side } => x[*a] - x[*b] - T::cst(side * value),
            Fixed { a } => x[*a] - T::cst(value),
            Mid { m, a, b } => x[*m].mulf(2.0) - x[*a] - x[*b],
            Distance { p, q } => pt(x, *q).sub(pt(x, *p)).norm() - T::cst(value),
            PointLine { p, a, b, side } => {
                sdist(pt(x, *p), pt(x, *a), pt(x, *b)) - T::cst(side * value)
            }
            CircleLine {
                c,
                r,
                a,
                b,
                side,
                near,
            } => {
                sdist(pt(x, *c), pt(x, *a), pt(x, *b))
                    - (rad(x, r).mulf(*near) + T::cst(value)).mulf(*side)
            }
            LineLine {
                a1,
                a2,
                b1,
                b2,
                side,
            } => {
                let mid = pt(x, *b1).add(pt(x, *b2)).mulf(0.5);
                sdist(mid, pt(x, *a1), pt(x, *a2)) - T::cst(side * value)
            }
            Parallel { a1, a2, b1, b2 } => {
                let u = pt(x, *a2).sub(pt(x, *a1)).unit();
                u.cross(pt(x, *b2).sub(pt(x, *b1)))
            }
            Perpendicular { a1, a2, b1, b2 } => {
                let u = pt(x, *a2).sub(pt(x, *a1)).unit();
                u.dot(pt(x, *b2).sub(pt(x, *b1)))
            }
            DirParallel { a1, a2, b1, b2 } => {
                let u = pt(x, *a2).sub(pt(x, *a1)).unit();
                let v = pt(x, *b2).sub(pt(x, *b1)).unit();
                u.cross(v).mulf(scale)
            }
            DirPerp { a1, a2, b1, b2 } => {
                let u = pt(x, *a2).sub(pt(x, *a1)).unit();
                let v = pt(x, *b2).sub(pt(x, *b1)).unit();
                u.dot(v).mulf(scale)
            }
            DirEllipse { c, a, b, t, l1, l2 } => {
                let u = ellipse_d1(x, *c, *a, *b, *t).unit();
                let v = pt(x, *l2).sub(pt(x, *l1)).unit();
                u.cross(v).mulf(scale)
            }
            DirEllipsePerp { c, a, b, t, l1, l2 } => {
                let u = ellipse_d1(x, *c, *a, *b, *t).unit();
                let v = pt(x, *l2).sub(pt(x, *l1)).unit();
                u.dot(v).mulf(scale)
            }
            EqualLength { a1, a2, b1, b2 } => {
                pt(x, *a2).sub(pt(x, *a1)).norm() - pt(x, *b2).sub(pt(x, *b1)).norm()
            }
            RadDiff { a, b } => rad(x, a) - rad(x, b),
            RadGap { a, b, side } => rad(x, b) - rad(x, a) - T::cst(side * value),
            CircleGap {
                c1,
                r1,
                c2,
                r2,
                inside,
                f1,
                f2,
            } => {
                let d = pt(x, *c2).sub(pt(x, *c1)).norm();
                let gap = if *inside == 0.0 {
                    d + rad(x, r1).mulf(*f1) + rad(x, r2).mulf(*f2)
                } else {
                    (rad(x, r1) - rad(x, r2)).mulf(*inside) - d
                };
                gap - T::cst(value)
            }
            CirclePointGap {
                c,
                r,
                p,
                side,
                near,
            } => {
                pt(x, *p).sub(pt(x, *c)).norm().mulf(*side) - rad(x, r).mulf(*near) - T::cst(value)
            }
            Radius { r, factor } => rad(x, r).mulf(*factor) - T::cst(value),
            OnCircle { p, c, r } => pt(x, *p).sub(pt(x, *c)).norm() - rad(x, r),
            Angle {
                a1,
                a2,
                b1,
                b2,
                flip,
                sigma,
            } => {
                let da = pt(x, *a2).sub(pt(x, *a1));
                let db = pt(x, *b2).sub(pt(x, *b1)).mulf(*flip);
                let theta = da.cross(db).atan2(da.dot(db));
                let target = wrap_angle(theta.val() - sigma * value);
                shifted(theta, target).mulf(scale)
            }
            ArcMid { m, c, s, e, axis } => {
                let (cv, sv) = (pt(x, *c), pt(x, *s));
                let ch = pt(x, *e).sub(sv);
                let dir = V2::new(ch.y, -ch.x).unit();
                let r = sv.sub(cv).norm();
                pt(x, *m).sub(cv.add(dir.mul(r))).get(*axis)
            }
            ArcLen { c, s, e } => {
                let cv = pt(x, *c);
                let (vs, ve) = (pt(x, *s).sub(cv), pt(x, *e).sub(cv));
                let theta = vs.cross(ve).atan2(vs.dot(ve));
                let sweep = if theta.val() <= 0.0 {
                    theta + T::cst(std::f64::consts::TAU)
                } else {
                    theta
                };
                vs.norm() * sweep - T::cst(value)
            }
            // As an angle between lines: the turn from the start's
            // direction to the end's, wrapped about the value. A sweep is
            // in (0, 2 pi), so the end's direction alone decides it.
            ArcSweep { c, s, e } => {
                let cv = pt(x, *c);
                let (vs, ve) = (pt(x, *s).sub(cv), pt(x, *e).sub(cv));
                let theta = vs.cross(ve).atan2(vs.dot(ve));
                let target = wrap_angle(theta.val() - value);
                shifted(theta, target).mulf(scale)
            }
            SymMid { p, q, a, b } => {
                let mid = pt(x, *p).add(pt(x, *q)).mulf(0.5);
                sdist(mid, pt(x, *a), pt(x, *b))
            }
            SymPerp { p, q, a, b } => {
                let u = pt(x, *b).sub(pt(x, *a)).unit();
                u.dot(pt(x, *q).sub(pt(x, *p)))
            }
            MirrorDir { c, e, rc, rp, a, b } => {
                let u = pt(x, *b).sub(pt(x, *a)).unit();
                let r = pt(x, *rp).sub(pt(x, *rc));
                let m = u.mul(r.dot(u)).mulf(2.0).sub(r);
                // The angle from the mirrored direction, times its length:
                // at the solution the same value and gradient as
                // `unit(e - c) x m`, but no second root with `e` on the
                // opposite side of `c` (mitcad#3491: a mirrored arc's end
                // that nothing else holds would flip there).
                let w = pt(x, *e).sub(pt(x, *c)).unit();
                w.cross(m).atan2(w.dot(m)) * m.norm()
            }
            TanLineCircle { a, b, c, r, side } => {
                sdist(pt(x, *c), pt(x, *a), pt(x, *b)) - rad(x, r).mulf(*side)
            }
            TanLineAt { a, b, e, c } => {
                let u = pt(x, *b).sub(pt(x, *a)).unit();
                u.dot(pt(x, *e).sub(pt(x, *c)))
            }
            TanCircles {
                c1,
                r1,
                c2,
                r2,
                internal,
            } => {
                let d = pt(x, *c2).sub(pt(x, *c1)).norm();
                if *internal == 0.0 {
                    d - (rad(x, r1) + rad(x, r2))
                } else {
                    d - (rad(x, r1) - rad(x, r2)).mulf(*internal)
                }
            }
            TanCirclesAt { e, c1, c2 } => {
                let ev = pt(x, *e);
                ev.sub(pt(x, *c1)).unit().cross(ev.sub(pt(x, *c2)))
            }
            TanEllipseCircle {
                c,
                a,
                b,
                t,
                centre,
                r,
                tangent,
            } => {
                let cv = pt(x, *c);
                let av = pt(x, *a).sub(cv);
                let bv = av.perp().mul(x[*b] / av.norm());
                let tv = x[*t];
                let radial = cv
                    .add(av.mul(tv.cos()))
                    .add(bv.mul(tv.sin()))
                    .sub(pt(x, *centre));
                if *tangent {
                    ellipse_d1(x, *c, *a, *b, *t).unit().dot(radial)
                } else {
                    radial.norm() - rad(x, r)
                }
            }
            TanEllipseAt { e, c, a, b, centre } => {
                // With `A` the major semi-axis and `A'` its left
                // perpendicular, the ellipse is
                // `(d.A)^2 / |A|^4 + (d.A')^2 / (|A|^2 b^2) = 1` for
                // `d = p - c`; its gradient scaled by `|A|^4 b^2 / 2`:
                // `b^2 (d.A) A + |A|^2 (d.A') A'`.
                let ev = pt(x, *e);
                let av = pt(x, *a).sub(pt(x, *c));
                let ap = av.perp();
                let d = ev.sub(pt(x, *c));
                let n = av
                    .mul(x[*b] * x[*b] * d.dot(av))
                    .add(ap.mul(av.dot(av) * d.dot(ap)));
                n.unit().cross(ev.sub(pt(x, *centre)))
            }
            // A line touching a full ellipse (mitcad#4623).
            EllipseOnLine { c, a, b, t, l1, l2 } => {
                let cv = pt(x, *c);
                let av = pt(x, *a).sub(cv);
                let bv = av.perp().mul(x[*b] / av.norm());
                let tv = x[*t];
                let ep = cv.add(av.mul(tv.cos())).add(bv.mul(tv.sin()));
                sdist(ep, pt(x, *l1), pt(x, *l2))
            }
            TanEllipseLineAt { e, c, a, b, l1, l2 } => {
                // The gradient as in TanEllipseAt.
                let av = pt(x, *a).sub(pt(x, *c));
                let ap = av.perp();
                let d = pt(x, *e).sub(pt(x, *c));
                let n = av
                    .mul(x[*b] * x[*b] * d.dot(av))
                    .add(ap.mul(av.dot(av) * d.dot(ap)));
                let v = pt(x, *l2).sub(pt(x, *l1)).unit();
                n.unit().dot(v).mulf(scale)
            }
            Curvature { a, b } => (a.eval(x) + b.eval(x)).mulf(scale * scale),
            Ellipse {
                p,
                c,
                a,
                b,
                t,
                axis,
            } => {
                let cv = pt(x, *c);
                let av = pt(x, *a).sub(cv);
                let ratio = x[*b] / av.norm();
                let tv = x[*t];
                let ep = cv
                    .add(av.mul(tv.cos()))
                    .add(av.perp().mul(ratio * tv.sin()));
                pt(x, *p).sub(ep).get(*axis)
            }
            Spline {
                basis,
                first,
                ctrl,
                t,
                what,
            } => {
                let zero = T::cst(0.0);
                let mut cp = vec![V2::new(zero, zero); basis.n_ctrl()];
                for (i, p) in ctrl.iter().enumerate() {
                    cp[first + i] = pt(x, *p);
                }
                let tv = match *t {
                    TParam::Const(v) => T::cst(v),
                    TParam::Var(i) => x[i],
                };
                let ders = match what {
                    SplineEq::Coord { .. }
                    | SplineEq::OnLine { .. }
                    | SplineEq::OnCircle { .. } => 0,
                    SplineEq::TanLine { .. }
                    | SplineEq::PerpLine { .. }
                    | SplineEq::TanCircle { .. }
                    | SplineEq::First { .. }
                    | SplineEq::FirstVar { .. }
                    | SplineEq::Speed { .. } => 1,
                    SplineEq::Second { .. } => 2,
                    SplineEq::Periodic { order, .. } => *order,
                };
                let ev = basis.eval(&cp, tv, ders);
                match what {
                    SplineEq::Coord { p, axis } => pt(x, *p).sub(ev.p).get(*axis),
                    SplineEq::Second { axis } => ev.d2.get(*axis),
                    SplineEq::First { axis, value } => ev.d1.get(*axis) - T::cst(*value),
                    SplineEq::FirstVar { axis, d } => ev.d1.get(*axis) - x[*d],
                    SplineEq::Speed { value } => ev.d1.norm() - T::cst(*value),
                    SplineEq::OnLine { a, b } => sdist(ev.p, pt(x, *a), pt(x, *b)),
                    SplineEq::TanLine { a, b } => {
                        let u = pt(x, *b).sub(pt(x, *a)).unit();
                        u.cross(ev.d1.unit()).mulf(scale)
                    }
                    // Perpendicular to a spline (mitcad#3902).
                    SplineEq::PerpLine { a, b } => {
                        let u = pt(x, *b).sub(pt(x, *a)).unit();
                        u.dot(ev.d1.unit()).mulf(scale)
                    }
                    SplineEq::OnCircle { c, r } => ev.p.sub(pt(x, *c)).norm() - rad(x, r),
                    SplineEq::TanCircle { c } => {
                        ev.p.sub(pt(x, *c)).unit().dot(ev.d1.unit()).mulf(scale)
                    }
                    SplineEq::Periodic { order, axis } => {
                        let end = basis.eval(&cp, T::cst(basis.domain().1), *order);
                        if *order == 1 {
                            ev.d1.sub(end.d1).get(*axis)
                        } else {
                            ev.d2.sub(end.d2).get(*axis)
                        }
                    }
                }
            }
            Shift { a, b, by } => x[*b] - x[*a] - T::cst(*by),
            Turned {
                c,
                p,
                q,
                cos,
                sin,
                axis,
            } => {
                let cv = pt(x, *c);
                let r = pt(x, *p).sub(cv);
                let turned = V2::new(
                    r.x.mulf(*cos) - r.y.mulf(*sin),
                    r.x.mulf(*sin) + r.y.mulf(*cos),
                );
                pt(x, *q).sub(cv).sub(turned).get(*axis)
            }
            TurnedDir {
                ca,
                a,
                cb,
                b,
                cos,
                sin,
            } => {
                let r = pt(x, *a).sub(pt(x, *ca));
                let turned = V2::new(
                    r.x.mulf(*cos) - r.y.mulf(*sin),
                    r.x.mulf(*sin) + r.y.mulf(*cos),
                );
                pt(x, *b).sub(pt(x, *cb)).unit().cross(turned)
            }
            EqualSpacing { a, b, c, how } => interval(x, *a, *b, *how) - interval(x, *b, *c, *how),
            Spacing { a, b, how, side } => interval(x, *a, *b, *how) - T::cst(side * value),
            PerpCircles { c1, r1, c2, r2 } => {
                let d = pt(x, *c2).sub(pt(x, *c1)).norm();
                let (a, b) = (rad(x, r1), rad(x, r2));
                d - (a * a + b * b).sqrt()
            }
            // Points on offsets of curves (mitcad#2278).
            OnOffset {
                p,
                src,
                t,
                left,
                axis,
            } => {
                let (at, n) = offset_frame(x, src, *t);
                pt(x, *p).sub(at.add(n.mulf(*left))).get(*axis)
            }
            OnOffsetCorner {
                p,
                corner,
                a,
                b,
                s,
                axis,
            } => {
                let (_, na) = offset_frame(x, &a.0, a.1);
                let (_, nb) = offset_frame(x, &b.0, b.1);
                let sv = x[*s];
                let dir = na
                    .mulf(a.2)
                    .mul(T::cst(1.0) - sv)
                    .add(nb.mulf(b.2).mul(sv))
                    .unit();
                let at = pt(x, *corner).add(dir.mulf(a.2.abs()));
                pt(x, *p).sub(at).get(*axis)
            }
            // Radial rows of sketch circular patterns (mitcad#2693).
            MovedOut {
                c,
                p,
                q,
                m,
                cos,
                sin,
                distance,
                axis,
            } => {
                let turn = |r: V2<T>| {
                    V2::new(
                        r.x.mulf(*cos) - r.y.mulf(*sin),
                        r.x.mulf(*sin) + r.y.mulf(*cos),
                    )
                };
                let cv = pt(x, *c);
                let mut sum = V2::new(T::cst(0.0), T::cst(0.0));
                for k in m {
                    sum = sum.add(pt(x, *k));
                }
                let middle = sum.mulf(1.0 / m.len().max(1) as f64);
                let out = turn(middle.sub(cv).unit()).mulf(*distance);
                let at = cv.add(turn(pt(x, *p).sub(cv))).add(out);
                pt(x, *q).sub(at).get(*axis)
            }
            TurnedVec {
                p0,
                p,
                q0,
                q,
                cos,
                sin,
                axis,
            } => {
                let r = pt(x, *p).sub(pt(x, *p0));
                let turned = V2::new(
                    r.x.mulf(*cos) - r.y.mulf(*sin),
                    r.x.mulf(*sin) + r.y.mulf(*cos),
                );
                pt(x, *q).sub(pt(x, *q0)).sub(turned).get(*axis)
            }
            // Tangent handles of fitted splines (mitcad#3619).
            ArrowAxis { a, axis } => arrow(x, *a).get(*axis),
            // The two sides of one fit point share its tangent's unknowns:
            // parallel by construction. An exact zero, as its derivatives
            // only cancel to rounding noise, which the analysis would take
            // for a row of its own instead of a redundant one.
            ArrowParallel {
                a: Arrow::Scaled(p, _),
                b: Arrow::Scaled(q, _),
            } if p == q => T::cst(0.0),
            ArrowParallel { a, b } => arrow(x, *a).unit().cross(arrow(x, *b)),
            ArrowPerp { a, b } => arrow(x, *a).unit().dot(arrow(x, *b)),
            ArrowEqual { a, b } => arrow(x, *a).norm() - arrow(x, *b).norm(),
            ArrowLength { a } => arrow(x, *a).norm() - T::cst(value),
            ArrowAngle { a, b, flip, sigma } => {
                let da = arrow(x, *a);
                let db = arrow(x, *b).mulf(*flip);
                let theta = da.cross(db).atan2(da.dot(db));
                let target = wrap_angle(theta.val() - sigma * value);
                shifted(theta, target).mulf(scale)
            }
            ArrowTip { p, from, a, axis } => {
                pt(x, *p).sub(pt(x, *from)).sub(arrow(x, *a)).get(*axis)
            }
            // Guided copies and size increments of sketch patterns
            // (mitcad#3525).
            Slid { a, b, by, dir } => {
                let d = pt(x, *b).sub(pt(x, *a));
                (d.x - T::cst(by[0])).mulf(dir[1]) - (d.y - T::cst(by[1])).mulf(dir[0])
            }
            RadStep { a, b, by } => rad(x, b) - rad(x, a) - T::cst(*by),
            // Circles tangent to offsets of curves (mitcad#3847).
            TangentOffset {
                c,
                r,
                src,
                t,
                left,
                side,
                axis,
            } => {
                let (at, n) = offset_frame(x, src, *t);
                let reach = T::cst(*left) + rad(x, r).mulf(*side);
                pt(x, *c).sub(at.add(n.mul(reach))).get(*axis)
            }
            // Perpendicular to the offset of a curve (mitcad#3902).
            OffsetLine {
                a,
                b,
                src,
                t,
                left,
                normal,
            } => {
                let (at, n) = offset_frame(x, src, *t);
                let (a, b) = (pt(x, *a), pt(x, *b));
                if *normal {
                    b.sub(a).unit().cross(n).mulf(scale)
                } else {
                    sdist(at.add(n.mulf(*left)), a, b)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scalar::{Dual, LANES};
    use crate::spline::clamped_uniform_knots;

    /// Every residual's dual-number derivatives match central differences.
    #[test]
    fn jacobians_match_finite_differences() {
        let basis = Arc::new(SplineBasis {
            degree: 3,
            knots: clamped_uniform_knots(5, 3),
            weights: vec![1.0, 1.2, 0.8, 1.0, 1.1],
        });
        let x0: Vec<f64> = vec![
            0.3, 0.1, 2.0, 0.4, 1.1, 3.0, -0.5, 2.2, 0.9, 1.7, 2.5, -1.0, 0.45, 1.3,
        ];
        let kinds = vec![
            EqKind::Distance {
                p: [0, 1],
                q: [2, 3],
            },
            EqKind::PointLine {
                p: [0, 1],
                a: [2, 3],
                b: [4, 5],
                side: 1.0,
            },
            EqKind::CircleLine {
                c: [0, 1],
                r: Rad::Param(12),
                a: [2, 3],
                b: [4, 5],
                side: -1.0,
                near: 1.0,
            },
            // From the far side (mitcad#2451).
            EqKind::CircleLine {
                c: [0, 1],
                r: Rad::Param(12),
                a: [2, 3],
                b: [4, 5],
                side: 1.0,
                near: -1.0,
            },
            EqKind::LineLine {
                a1: [0, 1],
                a2: [2, 3],
                b1: [4, 5],
                b2: [6, 7],
                side: -1.0,
            },
            EqKind::Parallel {
                a1: [0, 1],
                a2: [2, 3],
                b1: [4, 5],
                b2: [6, 7],
            },
            EqKind::Perpendicular {
                a1: [0, 1],
                a2: [2, 3],
                b1: [4, 5],
                b2: [6, 7],
            },
            EqKind::DirParallel {
                a1: [0, 1],
                a2: [2, 3],
                b1: [4, 5],
                b2: [6, 7],
            },
            EqKind::DirPerp {
                a1: [0, 1],
                a2: [2, 3],
                b1: [4, 5],
                b2: [6, 7],
            },
            EqKind::DirEllipse {
                c: [2, 3],
                a: [4, 5],
                b: 8,
                t: 9,
                l1: [0, 1],
                l2: [6, 7],
            },
            EqKind::DirEllipsePerp {
                c: [2, 3],
                a: [4, 5],
                b: 8,
                t: 9,
                l1: [0, 1],
                l2: [6, 7],
            },
            EqKind::Curvature {
                a: CurvTerm::Ellipse {
                    c: [2, 3],
                    a: [4, 5],
                    b: 8,
                    t: 9,
                    sign: -1.0,
                },
                b: CurvTerm::Arc {
                    c: [0, 1],
                    s: [6, 7],
                    sign: 1.0,
                },
            },
            EqKind::EqualLength {
                a1: [0, 1],
                a2: [2, 3],
                b1: [4, 5],
                b2: [6, 7],
            },
            EqKind::RadDiff {
                a: Rad::Param(8),
                b: Rad::Dist([0, 1], [2, 3]),
            },
            EqKind::RadGap {
                a: Rad::Dist([0, 1], [2, 3]),
                b: Rad::Param(8),
                side: -1.0,
            },
            EqKind::CircleGap {
                c1: [0, 1],
                r1: Rad::Param(8),
                c2: [2, 3],
                r2: Rad::Dist([2, 3], [4, 5]),
                inside: 0.0,
                f1: -1.0,
                f2: -1.0,
            },
            // The near side of the first, the far side of the second
            // (mitcad#2451).
            EqKind::CircleGap {
                c1: [0, 1],
                r1: Rad::Param(8),
                c2: [2, 3],
                r2: Rad::Dist([2, 3], [4, 5]),
                inside: 0.0,
                f1: -1.0,
                f2: 1.0,
            },
            EqKind::CircleGap {
                c1: [0, 1],
                r1: Rad::Param(12),
                c2: [2, 3],
                r2: Rad::Param(9),
                inside: -1.0,
                f1: -1.0,
                f2: -1.0,
            },
            EqKind::CirclePointGap {
                c: [0, 1],
                r: Rad::Param(9),
                p: [4, 5],
                side: -1.0,
                near: -1.0,
            },
            // From the far side (mitcad#2451).
            EqKind::CirclePointGap {
                c: [0, 1],
                r: Rad::Param(9),
                p: [4, 5],
                side: 1.0,
                near: -1.0,
            },
            EqKind::OnCircle {
                p: [4, 5],
                c: [0, 1],
                r: Rad::Param(9),
            },
            EqKind::Angle {
                a1: [0, 1],
                a2: [2, 3],
                b1: [4, 5],
                b2: [6, 7],
                flip: -1.0,
                sigma: 1.0,
            },
            EqKind::ArcMid {
                m: [6, 7],
                c: [0, 1],
                s: [2, 3],
                e: [4, 5],
                axis: 0,
            },
            EqKind::ArcMid {
                m: [6, 7],
                c: [0, 1],
                s: [2, 3],
                e: [4, 5],
                axis: 1,
            },
            EqKind::ArcLen {
                c: [0, 1],
                s: [2, 3],
                e: [4, 5],
            },
            EqKind::ArcSweep {
                c: [0, 1],
                s: [2, 3],
                e: [4, 5],
            },
            // Tangent handles (mitcad#3619).
            EqKind::ArrowAxis {
                a: Arrow::Scaled([0, 1], -0.25),
                axis: 1,
            },
            EqKind::ArrowParallel {
                a: Arrow::Between([2, 3], [4, 5]),
                b: Arrow::Scaled([0, 1], 0.5),
            },
            EqKind::ArrowPerp {
                a: Arrow::Scaled([6, 7], 0.3),
                b: Arrow::Scaled([0, 1], -0.5),
            },
            EqKind::ArrowEqual {
                a: Arrow::Scaled([0, 1], 0.5),
                b: Arrow::Between([2, 3], [4, 5]),
            },
            EqKind::ArrowLength {
                a: Arrow::Scaled([0, 1], 0.5),
            },
            EqKind::ArrowAngle {
                a: Arrow::Scaled([0, 1], 0.5),
                b: Arrow::Between([2, 3], [4, 5]),
                flip: -1.0,
                sigma: 1.0,
            },
            // The point at a handle's tip (mitcad#6707).
            EqKind::ArrowTip {
                p: [2, 3],
                from: [4, 5],
                a: Arrow::Scaled([0, 1], 0.5),
                axis: 1,
            },
            EqKind::SymMid {
                p: [0, 1],
                q: [2, 3],
                a: [4, 5],
                b: [6, 7],
            },
            EqKind::SymPerp {
                p: [0, 1],
                q: [2, 3],
                a: [4, 5],
                b: [6, 7],
            },
            EqKind::MirrorDir {
                c: [0, 1],
                e: [2, 3],
                rc: [4, 5],
                rp: [6, 7],
                a: [8, 9],
                b: [10, 11],
            },
            EqKind::TanLineCircle {
                a: [0, 1],
                b: [2, 3],
                c: [4, 5],
                r: Rad::Param(8),
                side: -1.0,
            },
            EqKind::TanLineAt {
                a: [0, 1],
                b: [2, 3],
                e: [4, 5],
                c: [6, 7],
            },
            EqKind::TanCircles {
                c1: [0, 1],
                r1: Rad::Param(8),
                c2: [2, 3],
                r2: Rad::Param(9),
                internal: 1.0,
            },
            EqKind::TanCirclesAt {
                e: [0, 1],
                c1: [2, 3],
                c2: [4, 5],
            },
            EqKind::TanEllipseCircle {
                c: [2, 3],
                a: [4, 5],
                b: 8,
                t: 9,
                centre: [0, 1],
                r: Rad::Param(12),
                tangent: false,
            },
            EqKind::TanEllipseCircle {
                c: [2, 3],
                a: [4, 5],
                b: 8,
                t: 9,
                centre: [0, 1],
                r: Rad::Dist([0, 1], [6, 7]),
                tangent: true,
            },
            EqKind::TanEllipseAt {
                e: [10, 11],
                c: [2, 3],
                a: [4, 5],
                b: 8,
                centre: [0, 1],
            },
            // A line touching a full ellipse (mitcad#4623).
            EqKind::EllipseOnLine {
                c: [2, 3],
                a: [4, 5],
                b: 8,
                t: 9,
                l1: [0, 1],
                l2: [6, 7],
            },
            EqKind::TanEllipseLineAt {
                e: [10, 11],
                c: [2, 3],
                a: [4, 5],
                b: 8,
                l1: [0, 1],
                l2: [6, 7],
            },
            EqKind::Ellipse {
                p: [0, 1],
                c: [2, 3],
                a: [4, 5],
                b: 8,
                t: 9,
                axis: 1,
            },
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Var(12),
                what: SplineEq::TanLine {
                    a: [8, 9],
                    b: [2, 3],
                },
            },
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Var(12),
                what: SplineEq::TanCircle { c: [8, 9] },
            },
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Const(0.3),
                what: SplineEq::Second { axis: 0 },
            },
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Const(0.0),
                what: SplineEq::Periodic { order: 1, axis: 0 },
            },
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Const(0.0),
                what: SplineEq::Periodic { order: 2, axis: 1 },
            },
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Const(0.3),
                what: SplineEq::First {
                    axis: 1,
                    value: 2.5,
                },
            },
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Const(1.0),
                what: SplineEq::Speed { value: 4.0 },
            },
            EqKind::Curvature {
                a: CurvTerm::Arc {
                    c: [8, 9],
                    s: [12, 13],
                    sign: -1.0,
                },
                b: CurvTerm::Spline {
                    basis: basis.clone(),
                    ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                    t: 1.0,
                    sign: -1.0,
                },
            },
            EqKind::Shift {
                a: 2,
                b: 5,
                by: 1.5,
            },
            EqKind::Turned {
                c: [0, 1],
                p: [2, 3],
                q: [4, 5],
                cos: 0.6,
                sin: 0.8,
                axis: 1,
            },
            EqKind::TurnedDir {
                ca: [0, 1],
                a: [2, 3],
                cb: [4, 5],
                b: [6, 7],
                cos: 0.6,
                sin: -0.8,
            },
            EqKind::EqualSpacing {
                a: [[0, 1], [0, 1]],
                b: [[2, 3], [4, 5]],
                c: [[6, 7], [6, 7]],
                how: Interval::Along([8, 9], [10, 11]),
            },
            EqKind::EqualSpacing {
                a: [[0, 1], [2, 3]],
                b: [[4, 5], [4, 5]],
                c: [[6, 7], [8, 9]],
                how: Interval::Distance,
            },
            EqKind::EqualSpacing {
                a: [[0, 1], [0, 1]],
                b: [[2, 3], [2, 3]],
                c: [[4, 5], [6, 7]],
                how: Interval::Axis(1),
            },
            EqKind::Spacing {
                a: [[0, 1], [2, 3]],
                b: [[4, 5], [4, 5]],
                how: Interval::Along([6, 7], [12, 13]),
                side: -1.0,
            },
            EqKind::Spacing {
                a: [[0, 1], [0, 1]],
                b: [[2, 3], [10, 11]],
                how: Interval::Distance,
                side: 1.0,
            },
            EqKind::PerpCircles {
                c1: [0, 1],
                r1: Rad::Param(8),
                c2: [2, 3],
                r2: Rad::Dist([2, 3], [4, 5]),
            },
            // Points on offsets of curves (mitcad#2278).
            EqKind::OnOffset {
                p: [0, 1],
                src: OffsetSrc::Line {
                    a: [2, 3],
                    b: [4, 5],
                },
                t: OffsetT::Var(12),
                left: -0.6,
                axis: 0,
            },
            EqKind::OnOffset {
                p: [0, 1],
                src: OffsetSrc::Round {
                    c: [2, 3],
                    r: Rad::Dist([2, 3], [4, 5]),
                },
                t: OffsetT::At([6, 7]),
                left: 0.4,
                axis: 1,
            },
            EqKind::OnOffset {
                p: [12, 13],
                src: OffsetSrc::Ellipse {
                    c: [0, 1],
                    a: [2, 3],
                    b: 9,
                },
                t: OffsetT::Var(11),
                left: 0.3,
                axis: 0,
            },
            EqKind::OnOffset {
                p: [10, 11],
                src: OffsetSrc::Spline {
                    basis: basis.clone(),
                    ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [8, 9]],
                },
                t: OffsetT::Var(12),
                left: -0.5,
                axis: 1,
            },
            EqKind::OnOffsetCorner {
                p: [10, 11],
                corner: [4, 5],
                a: (
                    OffsetSrc::Line {
                        a: [0, 1],
                        b: [4, 5],
                    },
                    OffsetT::Const(1.0),
                    0.5,
                ),
                b: (
                    OffsetSrc::Round {
                        c: [6, 7],
                        r: Rad::Dist([6, 7], [4, 5]),
                    },
                    OffsetT::At([4, 5]),
                    -0.5,
                ),
                s: 12,
                axis: 0,
            },
            // Radial rows of sketch circular patterns (mitcad#2693).
            EqKind::MovedOut {
                c: [0, 1],
                p: [2, 3],
                q: [4, 5],
                m: vec![[2, 3], [6, 7], [8, 9]],
                cos: 0.6,
                sin: 0.8,
                distance: 1.5,
                axis: 0,
            },
            EqKind::MovedOut {
                c: [0, 1],
                p: [2, 3],
                q: [4, 5],
                m: vec![[10, 11]],
                cos: 1.0,
                sin: 0.0,
                distance: -0.7,
                axis: 1,
            },
            EqKind::TurnedVec {
                p0: [0, 1],
                p: [2, 3],
                q0: [4, 5],
                q: [6, 7],
                cos: 0.6,
                sin: -0.8,
                axis: 1,
            },
            EqKind::Slid {
                a: [0, 1],
                b: [2, 3],
                by: [1.5, -0.5],
                dir: [0.6, 0.8],
            },
            EqKind::RadStep {
                a: Rad::Param(12),
                b: Rad::Dist([4, 5], [6, 7]),
                by: -0.4,
            },
            // Circles tangent to offsets of curves (mitcad#3847).
            EqKind::TangentOffset {
                c: [10, 11],
                r: Rad::Param(13),
                src: OffsetSrc::Spline {
                    basis: basis.clone(),
                    ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [8, 9]],
                },
                t: OffsetT::Var(12),
                left: -0.5,
                side: 1.0,
                axis: 0,
            },
            EqKind::TangentOffset {
                c: [12, 13],
                r: Rad::Dist([6, 7], [8, 9]),
                src: OffsetSrc::Ellipse {
                    c: [0, 1],
                    a: [2, 3],
                    b: 9,
                },
                t: OffsetT::Var(11),
                left: 0.3,
                side: -1.0,
                axis: 1,
            },
            EqKind::TangentOffset {
                c: [10, 11],
                r: Rad::Param(8),
                src: OffsetSrc::Line {
                    a: [2, 3],
                    b: [4, 5],
                },
                t: OffsetT::Var(12),
                left: 0.6,
                side: -1.0,
                axis: 1,
            },
            // Perpendicular to a spline and to an offset (mitcad#3902).
            EqKind::Spline {
                basis: basis.clone(),
                first: 0,
                ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [10, 11]],
                t: TParam::Var(12),
                what: SplineEq::PerpLine {
                    a: [8, 9],
                    b: [2, 3],
                },
            },
            EqKind::OffsetLine {
                a: [10, 11],
                b: [12, 13],
                src: OffsetSrc::Spline {
                    basis: basis.clone(),
                    ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [8, 9]],
                },
                t: OffsetT::Var(12),
                left: -0.5,
                normal: true,
            },
            EqKind::OffsetLine {
                a: [10, 11],
                b: [12, 13],
                src: OffsetSrc::Spline {
                    basis,
                    ctrl: vec![[0, 1], [2, 3], [4, 5], [6, 7], [8, 9]],
                },
                t: OffsetT::Var(12),
                left: 0.4,
                normal: false,
            },
            EqKind::OffsetLine {
                a: [8, 9],
                b: [10, 11],
                src: OffsetSrc::Round {
                    c: [0, 1],
                    r: Rad::Param(12),
                },
                t: OffsetT::Var(13),
                left: 0.3,
                normal: true,
            },
        ];
        let n = x0.len();
        for kind in &kinds {
            let mut grad = vec![0.0; n];
            for start in (0..n).step_by(LANES) {
                let xd: Vec<Dual> = (0..n)
                    .map(|i| {
                        let lane = (i >= start && i < start + LANES).then(|| i - start);
                        Dual::var(x0[i], lane)
                    })
                    .collect();
                let r = kind.residual(&xd, 0.7, 3.0);
                let end = (start + LANES).min(n);
                grad[start..end].copy_from_slice(&r.d[..end - start]);
            }
            // An equal spacing's reference line is a constant for the
            // derivatives (see `interval`).
            let reference: Vec<usize> = match kind {
                EqKind::EqualSpacing {
                    how: Interval::Along(p, q),
                    ..
                }
                | EqKind::Spacing {
                    how: Interval::Along(p, q),
                    ..
                } => vec![p[0], p[1], q[0], q[1]],
                _ => Vec::new(),
            };
            for i in 0..n {
                if reference.contains(&i) {
                    assert!(
                        grad[i].abs() <= 0.0,
                        "{kind:?}: d/dx{i} of the reference line"
                    );
                    continue;
                }
                let h = 1e-6;
                let mut xp = x0.clone();
                let mut xm = x0.clone();
                xp[i] += h;
                xm[i] -= h;
                let fd = (kind.residual(&xp, 0.7, 3.0) - kind.residual(&xm, 0.7, 3.0)) / (2.0 * h);
                assert!(
                    (fd - grad[i]).abs() < 1e-6 * (1.0 + fd.abs()),
                    "{kind:?}: d/dx{i} {} vs {fd}",
                    grad[i]
                );
            }
        }
    }

    /// A mirrored direction has one root (mitcad#3491): the end on the
    /// mirrored side is a solution, the opposite end is not.
    #[test]
    fn a_mirrored_direction_has_no_opposite_root() {
        let kind = EqKind::MirrorDir {
            c: [0, 1],
            e: [2, 3],
            rc: [4, 5],
            rp: [6, 7],
            a: [8, 9],
            b: [10, 11],
        };
        // About the y axis: (3, 1) from (5, 0) mirrors to (-3, 1) from (-5, 0).
        let at = |e: [f64; 2]| -> f64 {
            let x = [
                -5.0, 0.0, e[0], e[1], 5.0, 0.0, 8.0, 1.0, 0.0, -1.0, 0.0, 1.0,
            ];
            kind.residual(&x, 0.0, 1.0)
        };
        assert!(at([-8.0, 1.0]).abs() < 1e-12);
        assert!(at([-11.0, 2.0]).abs() < 1e-12, "any distance along it");
        assert!(at([-2.0, -1.0]).abs() > 1.0, "the opposite direction");
    }
}
