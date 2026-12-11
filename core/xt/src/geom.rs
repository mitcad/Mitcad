// SPDX-License-Identifier: MIT
//! XT geometry in the file's own terms (metres, the format's
//! parameterisations): NURBS data read and clamped, and the evaluation of
//! curves and surfaces at their parameters, which the conversion needs
//! for curves given in a surface's parameter space (SP-curves).
//!
//! The parameterisations are the XT format reference's, checked on the
//! corpus's trimmed SP-curves (their parameter curves through these at
//! their ends give the stored end points, for every surface kind here;
//! `core/sldprt/README.md`):
//! - line `P + t D`; circle `C + r X cos t + r Y sin t`, `Y = N x X`;
//!   ellipse alike with the major and minor radii;
//! - plane `P + u X + v Y`, `Y = N x X`;
//! - cylinder `P + r X cos u + r Y sin u + v A`, `Y = A x X`;
//! - cone `P + v A + (X cos u + Y sin u)(r + v tan a)`: it widens along
//!   its axis (the reference writes `- v A`; the files' SP-curves, 1015 of
//!   1015 on cones, fit `+ v A`);
//! - sphere `C + (X cos u + Y sin u) r cos v + r A sin v`;
//! - torus `C + (X cos u + Y sin u)(a + b cos v) + b A sin v`;
//! - swept surface `C(u) + v D`, a B-curve section continued past its
//!   range along its end's tangent (the files' intersection charts run
//!   there; [`Nurbs::eval_continued`]); spun surface: the profile `C(u)`
//!   turned by `v` about the axis;
//! - offset surface: the basis moved along its normal (with the sense of
//!   the surface) by the offset;
//! - B-curves and B-surfaces: NURBS, rational ones with their weights
//!   multiplied through the coordinates; a B-surface continued past its
//!   ranges linearly from its nearest point within them
//!   ([`NurbsSurface::eval_continued`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::read::{NodeRef, XtFile};
use crate::schema::node;

/// A NURBS curve or the rows of a surface in any dimension: degree, the
/// whole knot vector, and homogeneous poles (coordinates times weight,
/// then the weight; weight 1 when not rational).
#[derive(Clone, Debug, PartialEq)]
pub struct Nurbs {
    pub degree: usize,
    pub knots: Vec<f64>,
    /// `dim + 1` values per pole.
    pub poles: Vec<Vec<f64>>,
    pub rational: bool,
    pub periodic: bool,
    pub closed: bool,
}

/// A NURBS surface: `poles[iu * nv + iv]`, homogeneous.
#[derive(Clone, Debug, PartialEq)]
pub struct NurbsSurface {
    pub u_degree: usize,
    pub v_degree: usize,
    pub u_knots: Vec<f64>,
    pub v_knots: Vec<f64>,
    pub nu: usize,
    pub nv: usize,
    pub poles: Vec<Vec<f64>>,
    pub rational: bool,
    pub u_periodic: bool,
    pub v_periodic: bool,
    pub u_closed: bool,
    pub v_closed: bool,
}

/// The whole knot vector from the first `count` distinct knots and
/// multiplicities (the arrays may be longer than the curve's or surface's
/// knot count says, their rest unused: seen in the corpus with 79 entries
/// for 77 knots, the last two no multiplicities).
fn expand(knots: &[f64], mults: &[i64], count: Option<i64>) -> Result<Vec<f64>, String> {
    let n = count
        .and_then(|c| usize::try_from(c).ok())
        .unwrap_or(knots.len());
    if n > knots.len() || n > mults.len() || n < 2 {
        return Err("its knots and multiplicities do not match".into());
    }
    let (knots, mults) = (&knots[..n], &mults[..n]);
    let mut out = Vec::new();
    for (k, &m) in knots.iter().zip(mults) {
        let m = usize::try_from(m)
            .ok()
            .filter(|m| (1..=64).contains(m))
            .ok_or("a knot multiplicity is out of range")?;
        out.extend(std::iter::repeat_n(*k, m));
    }
    if out.windows(2).any(|w| w[1] < w[0] || !w[0].is_finite()) {
        return Err("its knots decrease".into());
    }
    Ok(out)
}

/// Homogeneous poles from the stored vertices (`dim` values each, the
/// last the weight when rational).
fn homogeneous(
    values: &[f64],
    count: usize,
    dim: usize,
    rational: bool,
) -> Result<Vec<Vec<f64>>, String> {
    if dim == 0 || values.len() < count.saturating_mul(dim) {
        return Err("it has fewer control points than it says".into());
    }
    Ok(values
        .chunks(dim)
        .take(count)
        .map(|c| {
            let mut p = c.to_vec();
            if !rational {
                p.push(1.0);
            }
            p
        })
        .collect())
}

/// The knots and poles of a NURBS_CURVE node.
pub fn nurbs_curve(n: NodeRef<'_>) -> Result<Nurbs, String> {
    let degree = usize::try_from(n.int("degree").unwrap_or(0))
        .ok()
        .filter(|d| (1..=25).contains(d))
        .ok_or("its degree is out of range")?;
    let count =
        usize::try_from(n.int("n_vertices").unwrap_or(0)).map_err(|_| "no control points")?;
    let dim = usize::try_from(n.int("vertex_dim").unwrap_or(0)).map_err(|_| "a bad dimension")?;
    let rational = n.int("rational").unwrap_or(0) != 0;
    let values = n
        .to("bspline_vertices")
        .map(|v| v.reals("vertices"))
        .unwrap_or_default();
    let knots = n.to("knots").map(|k| k.reals("knots")).unwrap_or_default();
    let mults = n
        .to("knot_mult")
        .map(|k| k.ints("mult"))
        .unwrap_or_default();
    let flat = expand(&knots, &mults, n.int("n_knots"))?;
    let poles = homogeneous(&values, count, dim, rational)?;
    if flat.len() != poles.len() + degree + 1 || poles.len() <= degree {
        return Err("its knots do not fit its control points".into());
    }
    Ok(Nurbs {
        degree,
        knots: flat,
        poles,
        rational,
        periodic: n.int("periodic").unwrap_or(0) != 0,
        closed: n.int("closed").unwrap_or(0) != 0,
    })
}

/// The knots and poles of a NURBS_SURF node.
pub fn nurbs_surface(n: NodeRef<'_>) -> Result<NurbsSurface, String> {
    let deg = |name: &str| {
        usize::try_from(n.int(name).unwrap_or(0))
            .ok()
            .filter(|d| (1..=25).contains(d))
            .ok_or("its degree is out of range")
    };
    let u_degree = deg("u_degree")?;
    let v_degree = deg("v_degree")?;
    let nu =
        usize::try_from(n.int("n_u_vertices").unwrap_or(0)).map_err(|_| "no control points")?;
    let nv =
        usize::try_from(n.int("n_v_vertices").unwrap_or(0)).map_err(|_| "no control points")?;
    let dim = usize::try_from(n.int("vertex_dim").unwrap_or(0)).map_err(|_| "a bad dimension")?;
    let rational = n.int("rational").unwrap_or(0) != 0;
    let values = n
        .to("bspline_vertices")
        .map(|v| v.reals("vertices"))
        .unwrap_or_default();
    let u_flat = expand(
        &n.to("u_knots")
            .map(|k| k.reals("knots"))
            .unwrap_or_default(),
        &n.to("u_knot_mult")
            .map(|k| k.ints("mult"))
            .unwrap_or_default(),
        n.int("n_u_knots"),
    )?;
    let v_flat = expand(
        &n.to("v_knots")
            .map(|k| k.reals("knots"))
            .unwrap_or_default(),
        &n.to("v_knot_mult")
            .map(|k| k.ints("mult"))
            .unwrap_or_default(),
        n.int("n_v_knots"),
    )?;
    let count = nu.checked_mul(nv).ok_or("too many control points")?;
    let poles = homogeneous(&values, count, dim, rational)?;
    if u_flat.len() != nu + u_degree + 1
        || v_flat.len() != nv + v_degree + 1
        || nu <= u_degree
        || nv <= v_degree
    {
        return Err("its knots do not fit its control points".into());
    }
    Ok(NurbsSurface {
        u_degree,
        v_degree,
        u_knots: u_flat,
        v_knots: v_flat,
        nu,
        nv,
        poles,
        rational,
        u_periodic: n.int("u_periodic").unwrap_or(0) != 0,
        v_periodic: n.int("v_periodic").unwrap_or(0) != 0,
        u_closed: n.int("u_closed").unwrap_or(0) != 0,
        v_closed: n.int("v_closed").unwrap_or(0) != 0,
    })
}

/// De Boor's evaluation of homogeneous poles at `t`.
fn de_boor(degree: usize, knots: &[f64], poles: &[Vec<f64>], t: f64) -> Vec<f64> {
    let n = poles.len();
    let p = degree.min(n.saturating_sub(1));
    let mut k = p;
    while k < n - 1 && knots[k + 1] <= t {
        k += 1;
    }
    let mut d: Vec<Vec<f64>> = (0..=p).map(|j| poles[k + j - p].clone()).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = k + j - p;
            let denom = knots[i + p + 1 - r] - knots[i];
            let a = if denom.abs() < 1e-300 {
                0.0
            } else {
                (t - knots[i]) / denom
            };
            let prev = d[j - 1].clone();
            for (x, q) in d[j].iter_mut().zip(prev) {
                *x = (1.0 - a) * q + a * *x;
            }
        }
    }
    d.swap_remove(p)
}

impl Nurbs {
    /// The range where the curve is defined.
    pub fn range(&self) -> (f64, f64) {
        (
            self.knots[self.degree],
            self.knots[self.knots.len() - 1 - self.degree],
        )
    }

    /// The point at `t` (Cartesian, without the weight).
    pub fn eval(&self, t: f64) -> Vec<f64> {
        let (a, b) = self.range();
        let t = if self.periodic && b > a && !(a..=b).contains(&t) {
            a + (t - a).rem_euclid(b - a)
        } else {
            t
        };
        let h = de_boor(self.degree, &self.knots, &self.poles, t.clamp(a, b));
        let w = h[h.len() - 1];
        let w = if w.abs() < 1e-300 { 1.0 } else { w };
        h[..h.len() - 1].iter().map(|x| x / w).collect()
    }

    /// The point at `t`, an open curve continued past its range along the
    /// tangent at the nearer end (`C(e) + (t - e) C'(e)`): the format's
    /// continuation of a swept surface's section, on which its intersection
    /// charts run past the section's range (the import lab, mitcad#2929:
    /// every chart point of the corpus's spines on swept supports lies on
    /// the support so, within a nanometre, and up to 2 mm off the
    /// polynomial continuation of the end span).
    pub fn eval_continued(&self, t: f64) -> Vec<f64> {
        let (a, b) = self.range();
        if self.periodic || b <= a || (a..=b).contains(&t) {
            return self.eval(t);
        }
        let (e, h) = if t < a {
            (a, 1e-6 * (b - a))
        } else {
            (b, -1e-6 * (b - a))
        };
        // The end's tangent by the one-sided difference of second order
        // (its error about h² times the third derivative, its rounding
        // about 1e-16 / h of the coordinates: both far below a nanometre).
        let (p0, p1, p2) = (self.eval(e), self.eval(e + h), self.eval(e + 2.0 * h));
        p0.iter()
            .zip(p1.iter().zip(&p2))
            .map(|(x0, (x1, x2))| {
                let d = (-3.0 * x0 + 4.0 * x1 - x2) / (2.0 * h);
                x0 + (t - e) * d
            })
            .collect()
    }

    /// Inserts the knot `t` once (Boehm), keeping the curve.
    fn insert(&mut self, t: f64) {
        let p = self.degree;
        let n = self.poles.len();
        let mut k = p;
        while k < n - 1 && self.knots[k + 1] <= t {
            k += 1;
        }
        let mut new_poles = Vec::with_capacity(n + 1);
        for i in 0..=n {
            if i + p <= k {
                new_poles.push(self.poles[i].clone());
            } else if i > k {
                new_poles.push(self.poles[i - 1].clone());
            } else {
                let denom = self.knots[i + p] - self.knots[i];
                let a = if denom.abs() < 1e-300 {
                    0.0
                } else {
                    (t - self.knots[i]) / denom
                };
                let q: Vec<f64> = self.poles[i - 1]
                    .iter()
                    .zip(&self.poles[i])
                    .map(|(x, y)| (1.0 - a) * x + a * y)
                    .collect();
                new_poles.push(q);
            }
        }
        self.knots.insert(k + 1, t);
        self.poles = new_poles;
    }

    /// The same curve with knots of multiplicity `degree + 1` at the ends
    /// of its range (OCCT's form; a periodic curve stays periodic in its
    /// flag).
    pub fn clamped(&self) -> Nurbs {
        let mut c = self.clone();
        let p = c.degree;
        let (a, b) = c.range();
        // Start: the knot `a` to multiplicity p, then the poles before the
        // one the curve passes through dropped.
        let count = |c: &Nurbs, t: f64| c.knots.iter().filter(|&&k| k == t).count();
        while count(&c, a) < p {
            c.insert(a);
        }
        let first = c.knots.iter().position(|&k| k == a).unwrap_or(0);
        if first > 0 {
            // The curve at `a` is pole `first - 1`.
            let drop = first - 1;
            c.poles.drain(..drop);
            c.knots.drain(..first);
            c.knots.insert(0, a);
        }
        while count(&c, b) < p {
            c.insert(b);
        }
        let last = c
            .knots
            .iter()
            .rposition(|&k| k == b)
            .unwrap_or(c.knots.len() - 1);
        let tail = c.knots.len() - 1 - last;
        if tail > 0 {
            let keep_poles = c.knots.len() - p - 1 - (tail - 1);
            c.poles.truncate(keep_poles);
            c.knots.truncate(last + 1);
            c.knots.push(b);
        }
        // Knots of multiplicity p + 1 at the ends at most (an end knot
        // repeated more is the same curve).
        while c.knots.len() > c.poles.len() + p + 1 && c.knots.get(1) == Some(&a) {
            c.knots.remove(0);
        }
        while c.knots.len() > c.poles.len() + p + 1 {
            c.knots.pop();
        }
        c
    }

    /// The curve clamped and continued by `by` (in its parameter) at both
    /// ends along its end tangents, exactly as [`Nurbs::eval_continued`]
    /// evaluates it: one more span at each end whose poles lie evenly on
    /// the tangent (with the end pole's weight: the span is then the
    /// tangent's polynomial, linear in the parameter), joined at a knot of
    /// multiplicity `degree`. Over its range the curve is unchanged. A
    /// periodic curve, or one of fewer than two poles, comes back clamped.
    pub fn continued(&self, by: f64) -> Nurbs {
        let c = self.clamped();
        let p = c.degree;
        let n = c.poles.len();
        if c.periodic || n < 2 || by.is_nan() || by <= 0.0 || c.knots.len() != n + p + 1 {
            return c;
        }
        let u = &c.knots;
        let start = end_tangent(&c.poles[0], &c.poles[1], u[1] - u[p + 1], p);
        let end = end_tangent(&c.poles[n - 1], &c.poles[n - 2], u[n + p - 1] - u[n - 1], p);
        let (Some(start), Some(end)) = (start, end) else {
            return c;
        };
        let along = |(point, tangent, w): ([f64; 3], [f64; 3], f64), s: f64| {
            let q = add(point, scale(tangent, s));
            vec![q[0] * w, q[1] * w, q[2] * w, w]
        };
        let mut poles: Vec<Vec<f64>> = (1..=p)
            .rev()
            .map(|k| along(start, -(k as f64) / p as f64 * by))
            .collect();
        poles.extend(c.poles.iter().cloned());
        poles.extend((1..=p).map(|k| along(end, k as f64 / p as f64 * by)));
        let knots = continued_knots(u, p, n, by);
        Nurbs {
            degree: p,
            knots,
            poles,
            rational: c.rational,
            periodic: false,
            closed: false,
        }
    }
}

/// A clamped knot vector of `n` poles of degree `p` with one more span of
/// length `by` at each end, joined at a knot of multiplicity `p`.
fn continued_knots(u: &[f64], p: usize, n: usize, by: f64) -> Vec<f64> {
    let (a, b) = (u[p], u[n]);
    let mut knots = vec![a - by; p + 1];
    knots.extend(std::iter::repeat_n(a, p));
    knots.extend_from_slice(&u[p + 1..n]);
    knots.extend(std::iter::repeat_n(b, p));
    knots.extend(std::iter::repeat_n(b + by, p + 1));
    knots
}

/// A clamped curve's end point, its derivative there and the end pole's
/// weight, from the end pole `last` (homogeneous, 3D), its neighbour `prev`
/// and the knot span of the derivative's end pole, `span` (at the end
/// `U[m + p] - U[m]`, m the last pole; at the start `U[1] - U[p + 1]`,
/// negative, since there `prev` follows `last`): `C' = (H' - C w') / w`
/// with `H' = p (last - prev) / span`. None where the end's weight is
/// nought or the poles are not 3D.
fn end_tangent(
    last: &[f64],
    prev: &[f64],
    span: f64,
    p: usize,
) -> Option<([f64; 3], [f64; 3], f64)> {
    if last.len() != 4 || prev.len() != 4 || last[3].abs() < 1e-300 || span == 0.0 {
        return None;
    }
    let w = last[3];
    let point = [last[0] / w, last[1] / w, last[2] / w];
    let k = p as f64 / span;
    let dh: Vec<f64> = (0..4).map(|i| k * (last[i] - prev[i])).collect();
    let tangent = [0, 1, 2].map(|i| (dh[i] - point[i] * dh[3]) / w);
    Some((point, tangent, w))
}

impl NurbsSurface {
    /// The poles of row `iu` (along v).
    fn row(&self, iu: usize) -> Vec<Vec<f64>> {
        self.poles[iu * self.nv..(iu + 1) * self.nv].to_vec()
    }

    pub fn u_range(&self) -> (f64, f64) {
        (
            self.u_knots[self.u_degree],
            self.u_knots[self.u_knots.len() - 1 - self.u_degree],
        )
    }

    pub fn v_range(&self) -> (f64, f64) {
        (
            self.v_knots[self.v_degree],
            self.v_knots[self.v_knots.len() - 1 - self.v_degree],
        )
    }

    /// The point at (u, v), Cartesian.
    pub fn eval(&self, u: f64, v: f64) -> [f64; 3] {
        let wrap = |t: f64, (a, b): (f64, f64), periodic: bool| {
            if periodic && b > a {
                a + (t - a).rem_euclid(b - a)
            } else {
                t.clamp(a, b)
            }
        };
        let u = wrap(u, self.u_range(), self.u_periodic);
        let v = wrap(v, self.v_range(), self.v_periodic);
        // Only the rows of u's knot span (the surface is evaluated many
        // times where points are found on it, crate::exact): each along v,
        // then those points along u with the span's knots.
        let p = self.u_degree.min(self.nu.saturating_sub(1));
        let mut k = p;
        while k < self.nu - 1 && self.u_knots[k + 1] <= u {
            k += 1;
        }
        let col: Vec<Vec<f64>> = (k - p..=k)
            .map(|iu| {
                de_boor(
                    self.v_degree,
                    &self.v_knots,
                    &self.poles[iu * self.nv..(iu + 1) * self.nv],
                    v,
                )
            })
            .collect();
        let h = de_boor(p, &self.u_knots[k - p..=k + p], &col, u);
        let w = if h[3].abs() < 1e-300 { 1.0 } else { h[3] };
        [h[0] / w, h[1] / w, h[2] / w]
    }

    /// The point at (u, v), the surface continued past its ranges (those
    /// not periodic) linearly from its nearest point within them, c:
    /// `S(c) + (u - cu) Su(c) + (v - cv) Sv(c)`. The format's continuation:
    /// its intersection charts run past their B-surfaces' ranges (by up to
    /// twice a range), and their points lie on the surfaces so continued
    /// (mitcad#2929: of 68 such chart points of two parts' blend spines, 49
    /// within 0.1 µm, most of them within picometres, the rest within 0.6
    /// µm; up to 4 mm off the end spans' polynomials). Swept surfaces continue their
    /// sections alike ([`Nurbs::eval_continued`]).
    pub fn eval_continued(&self, u: f64, v: f64) -> [f64; 3] {
        // The parameter within its range, and the step of the one-sided
        // difference into the range where it is outside (0 inside).
        let inside = |t: f64, (a, b): (f64, f64), periodic: bool| {
            if periodic || b <= a || (a..=b).contains(&t) {
                (t, 0.0)
            } else if t < a {
                (a, 1e-6 * (b - a))
            } else {
                (b, -1e-6 * (b - a))
            }
        };
        let (cu, hu) = inside(u, self.u_range(), self.u_periodic);
        let (cv, hv) = inside(v, self.v_range(), self.v_periodic);
        let s = self.eval(cu, cv);
        if hu == 0.0 && hv == 0.0 {
            return s;
        }
        // A first derivative at the range's end by the one-sided difference
        // of second order (its error about h² times the third derivative).
        let derivative = |p1: [f64; 3], p2: [f64; 3], h: f64| {
            [0, 1, 2].map(|k| (-3.0 * s[k] + 4.0 * p1[k] - p2[k]) / (2.0 * h))
        };
        let mut out = s;
        if hu != 0.0 {
            let d = derivative(self.eval(cu + hu, cv), self.eval(cu + 2.0 * hu, cv), hu);
            out = add(out, scale(d, u - cu));
        }
        if hv != 0.0 {
            let d = derivative(self.eval(cu, cv + hv), self.eval(cu, cv + 2.0 * hv), hv);
            out = add(out, scale(d, v - cv));
        }
        out
    }

    /// The surface clamped and continued by `by_u` and `by_v` (in its
    /// parameters) past both ends of its ranges, exactly as
    /// [`NurbsSurface::eval_continued`] evaluates it: one more span at each
    /// end of a range that is not periodic, joined at a knot of multiplicity
    /// the degree, whose poles go on linearly along the derivative across
    /// the end (`S(e, v) + (u - e) Su(e, v)`: Su's poles there are the end
    /// rows' differences), and in the corners the tangent plane of the
    /// corner (`S(c) + du Su(c) + dv Sv(c)`). Over its ranges the surface is
    /// unchanged. None for a rational surface (its derivative across an end
    /// is no B-spline of its own weights) or one of fewer than two rows or
    /// columns.
    pub fn continued(&self, by_u: f64, by_v: f64) -> Option<NurbsSurface> {
        let c = self.clamped();
        if c.rational || c.nu < 2 || c.nv < 2 || c.poles.iter().any(|q| q.len() != 4) {
            return None;
        }
        let (pu, pv) = (c.u_degree, c.v_degree);
        if c.u_knots.len() != c.nu + pu + 1 || c.v_knots.len() != c.nv + pv + 1 {
            return None;
        }
        let at = |i: usize, j: usize| {
            let q = &c.poles[i * c.nv + j];
            [q[0], q[1], q[2]]
        };
        // The derivative across an end of a clamped range: the degree times
        // the end pole's difference from its neighbour over the knot span
        // of the derivative's end pole.
        let difference =
            |a: [f64; 3], b: [f64; 3], p: usize, span: f64| scale(sub(a, b), p as f64 / span);
        let (uk, vk) = (&c.u_knots, &c.v_knots);
        let (nu, nv) = (c.nu, c.nv);
        // Su at the start (side 0) and the end (side 1) of u, per column j.
        let su: [Vec<[f64; 3]>; 2] = [
            (0..nv)
                .map(|j| difference(at(1, j), at(0, j), pu, uk[pu + 1] - uk[1]))
                .collect(),
            (0..nv)
                .map(|j| {
                    difference(
                        at(nu - 1, j),
                        at(nu - 2, j),
                        pu,
                        uk[nu + pu - 1] - uk[nu - 1],
                    )
                })
                .collect(),
        ];
        // Sv at the start and the end of v, per row i.
        let sv: [Vec<[f64; 3]>; 2] = [
            (0..nu)
                .map(|i| difference(at(i, 1), at(i, 0), pv, vk[pv + 1] - vk[1]))
                .collect(),
            (0..nu)
                .map(|i| {
                    difference(
                        at(i, nv - 1),
                        at(i, nv - 2),
                        pv,
                        vk[nv + pv - 1] - vk[nv - 1],
                    )
                })
                .collect(),
        ];
        let extend_u = !c.u_periodic && by_u > 0.0;
        let extend_v = !c.v_periodic && by_v > 0.0;
        // Each new row or column: the original index it starts from, the
        // side (0 the start, 1 the end; None an original one) and the step
        // past the end in the parameter.
        let lines = |n: usize, p: usize, by: f64, extend: bool| {
            let mut out: Vec<(usize, Option<usize>, f64)> = Vec::new();
            if extend {
                out.extend(
                    (1..=p)
                        .rev()
                        .map(|k| (0, Some(0), -(k as f64) / p as f64 * by)),
                );
            }
            out.extend((0..n).map(|i| (i, None, 0.0)));
            if extend {
                out.extend((1..=p).map(|k| (n - 1, Some(1), k as f64 / p as f64 * by)));
            }
            out
        };
        let rows = lines(nu, pu, by_u, extend_u);
        let columns = lines(nv, pv, by_v, extend_v);
        let mut poles = Vec::with_capacity(rows.len() * columns.len());
        for &(i, side_u, du) in &rows {
            for &(j, side_v, dv) in &columns {
                let mut q = at(i, j);
                if let Some(s) = side_u {
                    q = add(q, scale(su[s][j], du));
                }
                if let Some(s) = side_v {
                    q = add(q, scale(sv[s][i], dv));
                }
                poles.push(vec![q[0], q[1], q[2], 1.0]);
            }
        }
        Some(NurbsSurface {
            u_degree: pu,
            v_degree: pv,
            u_knots: if extend_u {
                continued_knots(uk, pu, nu, by_u)
            } else {
                uk.clone()
            },
            v_knots: if extend_v {
                continued_knots(vk, pv, nv, by_v)
            } else {
                vk.clone()
            },
            nu: rows.len(),
            nv: columns.len(),
            poles,
            rational: false,
            u_periodic: c.u_periodic,
            v_periodic: c.v_periodic,
            u_closed: c.u_closed && !extend_u,
            v_closed: c.v_closed && !extend_v,
        })
    }

    /// The same surface clamped at the ends of both ranges.
    pub fn clamped(&self) -> NurbsSurface {
        // Along v: each row as a curve.
        let rows: Vec<Nurbs> = (0..self.nu)
            .map(|iu| {
                Nurbs {
                    degree: self.v_degree,
                    knots: self.v_knots.clone(),
                    poles: self.row(iu),
                    rational: self.rational,
                    periodic: self.v_periodic,
                    closed: self.v_closed,
                }
                .clamped()
            })
            .collect();
        let nv = rows[0].poles.len();
        let v_knots = rows[0].knots.clone();
        // Along u: each column, its poles' coordinates of all rows side by
        // side.
        let columns = Nurbs {
            degree: self.u_degree,
            knots: self.u_knots.clone(),
            poles: rows
                .iter()
                .map(|r| r.poles.iter().flatten().copied().collect())
                .collect(),
            rational: self.rational,
            periodic: self.u_periodic,
            closed: self.u_closed,
        }
        .clamped();
        let width = self.poles[0].len();
        let nu = columns.poles.len();
        let poles = columns
            .poles
            .iter()
            .flat_map(|stacked| {
                stacked
                    .chunks(width)
                    .map(<[f64]>::to_vec)
                    .collect::<Vec<_>>()
            })
            .collect();
        NurbsSurface {
            u_knots: columns.knots,
            v_knots,
            nu,
            nv,
            poles,
            ..self.clone()
        }
    }
}

/// Distinct knots and their multiplicities (knots closer than a
/// millionth of the range are one).
pub fn distinct(knots: &[f64]) -> (Vec<f64>, Vec<usize>) {
    let span = knots.last().copied().unwrap_or(0.0) - knots.first().copied().unwrap_or(0.0);
    let tol = span.abs() * 1e-12;
    let mut k: Vec<f64> = Vec::new();
    let mut m: Vec<usize> = Vec::new();
    for &t in knots {
        match k.last() {
            Some(&last) if (t - last).abs() <= tol => *m.last_mut().expect("a multiplicity") += 1,
            _ => {
                k.push(t);
                m.push(1);
            }
        }
    }
    (k, m)
}

pub(crate) fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn unit(a: [f64; 3]) -> [f64; 3] {
    let n = dot(a, a).sqrt();
    if n > 0.0 { scale(a, 1.0 / n) } else { a }
}

/// The point of a curve node at its parameter `t` (metres); None for kinds
/// it cannot evaluate (intersections, foreign curves, polylines).
pub fn curve_point(file: &XtFile, curve: u32, t: f64) -> Option<[f64; 3]> {
    Eval::new(file).curve_point(curve, t)
}

/// The evaluation of a file's curves and surfaces, its NURBS data parsed
/// once (a surface evaluated many times: feet of points, intersection
/// curves, blends; [`crate::exact`]).
pub struct Eval<'a> {
    pub file: &'a XtFile,
    surfaces: RefCell<HashMap<u32, Option<Rc<NurbsSurface>>>>,
    curves: RefCell<HashMap<u32, Option<Rc<Nurbs>>>>,
}

impl<'a> Eval<'a> {
    pub fn new(file: &'a XtFile) -> Eval<'a> {
        Eval {
            file,
            surfaces: RefCell::default(),
            curves: RefCell::default(),
        }
    }

    pub(crate) fn nurbs_surface(&self, n: NodeRef<'_>) -> Option<Rc<NurbsSurface>> {
        let key = n.index();
        if let Some(s) = self.surfaces.borrow().get(&key) {
            return s.clone();
        }
        let s = nurbs_surface(n).ok().map(Rc::new);
        self.surfaces.borrow_mut().insert(key, s.clone());
        s
    }

    pub(crate) fn nurbs_curve(&self, n: NodeRef<'_>) -> Option<Rc<Nurbs>> {
        let key = n.index();
        if let Some(c) = self.curves.borrow().get(&key) {
            return c.clone();
        }
        let c = nurbs_curve(n).ok().map(Rc::new);
        self.curves.borrow_mut().insert(key, c.clone());
        c
    }

    /// The point of a curve node at its parameter `t` (metres).
    pub fn curve_point(&self, curve: u32, t: f64) -> Option<[f64; 3]> {
        self.curve_point_depth(curve, t, 0)
    }

    /// The point of a surface node at (u, v) (metres).
    pub fn surface_point(&self, surface: u32, u: f64, v: f64) -> Option<[f64; 3]> {
        self.surface_point_depth(surface, u, v, 0)
    }

    /// The natural unit normal (du x dv) of a surface node, by differences.
    pub fn surface_normal(&self, surface: u32, u: f64, v: f64) -> Option<[f64; 3]> {
        self.surface_normal_depth(surface, u, v, 0)
    }

    fn curve_point_depth(&self, curve: u32, t: f64, depth: usize) -> Option<[f64; 3]> {
        let file = self.file;
        if depth > 8 {
            return None;
        }
        let c = file.node(curve)?;
        match c.node_type() {
            node::LINE => Some(add(c.vector("pvec")?, scale(c.vector("direction")?, t))),
            node::CIRCLE | node::ELLIPSE => {
                let (a, b) = if c.node_type() == node::CIRCLE {
                    let r = c.real("radius")?;
                    (r, r)
                } else {
                    (c.real("major_radius")?, c.real("minor_radius")?)
                };
                let n = c.vector("normal")?;
                let x = c.vector("x_axis")?;
                let y = cross(n, x);
                Some(add(
                    c.vector("centre")?,
                    add(scale(x, a * t.cos()), scale(y, b * t.sin())),
                ))
            }
            node::B_CURVE => {
                let p = self.nurbs_curve(c.to("nurbs")?)?.eval(t);
                (p.len() >= 3).then(|| [p[0], p[1], p[2]])
            }
            node::TRIMMED_CURVE => self.curve_point_depth(c.ptr("basis_curve")?, t, depth + 1),
            node::SP_CURVE => {
                let uv = self.nurbs_curve(c.to("b_curve")?.to("nurbs")?)?.eval(t);
                if uv.len() < 2 {
                    return None;
                }
                self.surface_point_depth(c.ptr("surface")?, uv[0], uv[1], depth + 1)
            }
            _ => None,
        }
    }

    /// The point of a swept surface's section at `t`: a B-curve continued
    /// past its range along its end's tangent ([`Nurbs::eval_continued`]),
    /// any other curve as it is.
    fn section_point(&self, curve: u32, t: f64, depth: usize) -> Option<[f64; 3]> {
        let c = self.file.node(curve)?;
        if c.node_type() == node::B_CURVE {
            let p = self.nurbs_curve(c.to("nurbs")?)?.eval_continued(t);
            return (p.len() >= 3).then(|| [p[0], p[1], p[2]]);
        }
        self.curve_point_depth(curve, t, depth)
    }

    fn surface_point_depth(&self, surface: u32, u: f64, v: f64, depth: usize) -> Option<[f64; 3]> {
        let file = self.file;
        if depth > 8 {
            return None;
        }
        let s = file.node(surface)?;
        let around = |x: [f64; 3], axis: [f64; 3]| (x, cross(axis, x));
        match s.node_type() {
            node::PLANE => {
                let n = s.vector("normal")?;
                let x = s.vector("x_axis")?;
                Some(add(
                    s.vector("pvec")?,
                    add(scale(x, u), scale(cross(n, x), v)),
                ))
            }
            node::CYLINDER => {
                let a = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, a);
                let r = s.real("radius")?;
                Some(add(
                    s.vector("pvec")?,
                    add(
                        scale(add(scale(x, u.cos()), scale(y, u.sin())), r),
                        scale(a, v),
                    ),
                ))
            }
            node::CONE => {
                let a = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, a);
                let tan = s.real("sin_half_angle")? / s.real("cos_half_angle")?;
                let rho = s.real("radius")? + v * tan;
                Some(add(
                    add(s.vector("pvec")?, scale(a, v)),
                    scale(add(scale(x, u.cos()), scale(y, u.sin())), rho),
                ))
            }
            node::SPHERE => {
                let a = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, a);
                let r = s.real("radius")?;
                Some(add(
                    s.vector("centre")?,
                    add(
                        scale(add(scale(x, u.cos()), scale(y, u.sin())), r * v.cos()),
                        scale(a, r * v.sin()),
                    ),
                ))
            }
            node::TORUS => {
                let a = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, a);
                let major = s.real("major_radius")?;
                let minor = s.real("minor_radius")?;
                Some(add(
                    s.vector("centre")?,
                    add(
                        scale(
                            add(scale(x, u.cos()), scale(y, u.sin())),
                            major + minor * v.cos(),
                        ),
                        scale(a, minor * v.sin()),
                    ),
                ))
            }
            node::B_SURFACE => Some(self.nurbs_surface(s.to("nurbs")?)?.eval_continued(u, v)),
            node::SWEPT_SURF => {
                let c = self.section_point(s.ptr("section")?, u, depth + 1)?;
                Some(add(c, scale(s.vector("sweep")?, v)))
            }
            node::SPUN_SURF => {
                let c = self.curve_point_depth(s.ptr("profile")?, u, depth + 1)?;
                let base = s.vector("base")?;
                let a = unit(s.vector("axis")?);
                let z = add(base, scale(a, dot(sub(c, base), a)));
                let r = sub(c, z);
                Some(add(z, add(scale(r, v.cos()), scale(cross(a, r), v.sin()))))
            }
            node::OFFSET_SURF => {
                let basis = s.ptr("surface")?;
                let p = self.surface_point_depth(basis, u, v, depth + 1)?;
                let n = self.surface_normal_depth(basis, u, v, depth + 1)?;
                let sense = if s.char("sense") == Some('-') {
                    -1.0
                } else {
                    1.0
                };
                Some(add(p, scale(n, s.real("offset")? * sense)))
            }
            _ => None,
        }
    }

    fn surface_normal_depth(&self, surface: u32, u: f64, v: f64, depth: usize) -> Option<[f64; 3]> {
        let h = 1e-6;
        let du = sub(
            self.surface_point_depth(surface, u + h, v, depth)?,
            self.surface_point_depth(surface, u - h, v, depth)?,
        );
        let dv = sub(
            self.surface_point_depth(surface, u, v + h, depth)?,
            self.surface_point_depth(surface, u, v - h, depth)?,
        );
        let n = cross(du, dv);
        (dot(n, n) > 0.0).then(|| unit(n))
    }
}

/// The point of a surface node at (u, v) (metres); None for kinds it
/// cannot evaluate (blends, foreign and mesh surfaces).
pub fn surface_point(file: &XtFile, surface: u32, u: f64, v: f64) -> Option<[f64; 3]> {
    Eval::new(file).surface_point(surface, u, v)
}

/// The natural unit normal (du x dv) of a surface node, by differences.
pub(crate) fn surface_normal(file: &XtFile, surface: u32, u: f64, v: f64) -> Option<[f64; 3]> {
    Eval::new(file).surface_normal(surface, u, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &[f64], b: &[f64]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    #[test]
    fn clamping_keeps_the_curve() {
        // A uniform cubic (unclamped) with five poles.
        let c = Nurbs {
            degree: 3,
            knots: (0..9).map(f64::from).collect(),
            poles: vec![
                vec![0.0, 0.0, 0.0, 1.0],
                vec![1.0, 2.0, 0.0, 1.0],
                vec![3.0, 3.0, 1.0, 1.0],
                vec![4.0, 1.0, 0.0, 1.0],
                vec![6.0, 0.0, 2.0, 1.0],
            ],
            rational: false,
            periodic: false,
            closed: false,
        };
        let k = c.clamped();
        assert_eq!(k.knots.len(), k.poles.len() + 4);
        let (a, b) = c.range();
        assert_eq!(k.range(), (a, b));
        assert_eq!(&k.knots[..4], &[a; 4]);
        assert_eq!(&k.knots[k.knots.len() - 4..], &[b; 4]);
        for i in 0..=10 {
            let t = a + (b - a) * f64::from(i) / 10.0;
            assert!(close(&c.eval(t), &k.eval(t)), "at {t}");
        }
        // Already clamped: the same.
        assert_eq!(k.clamped(), k);
    }

    #[test]
    fn a_surface_point_needs_only_its_span_rows() {
        // Five rows of four rational poles, degrees 2 and 3, uneven knots.
        let poles: Vec<Vec<f64>> = (0..5)
            .flat_map(|i| {
                (0..4).map(move |j| {
                    let w = 1.0 + 0.1 * f64::from(i * 4 + j % 3);
                    let (x, y) = (f64::from(i), f64::from(j));
                    vec![x * w, y * w, (x * y).sin() * w, w]
                })
            })
            .collect();
        let s = NurbsSurface {
            u_degree: 2,
            v_degree: 3,
            u_knots: vec![0.0, 0.0, 0.0, 0.3, 0.45, 1.0, 1.0, 1.0],
            v_knots: vec![0.0, 0.0, 0.0, 0.0, 2.0, 2.0, 2.0, 2.0],
            nu: 5,
            nv: 4,
            poles: poles.clone(),
            rational: true,
            u_periodic: false,
            v_periodic: false,
            u_closed: false,
            v_closed: false,
        };
        for i in 0..=10 {
            for j in 0..=10 {
                let (u, v) = (f64::from(i) / 10.0, f64::from(j) / 5.0);
                // Every row along v, then along u: the whole net.
                let col: Vec<Vec<f64>> = (0..5)
                    .map(|iu| de_boor(3, &s.v_knots, &poles[iu * 4..(iu + 1) * 4], v))
                    .collect();
                let h = de_boor(2, &s.u_knots, &col, u);
                let whole = [h[0] / h[3], h[1] / h[3], h[2] / h[3]];
                assert!(close(&s.eval(u, v), &whole), "at {u} {v}");
            }
        }
    }

    #[test]
    fn an_open_curve_continues_along_its_end_tangents() {
        // A cubic Bezier on [0, 2]: its end tangents are 3 (P3 - P2) / 2
        // and 3 (P1 - P0) / 2.
        let p = [
            [0.0, 0.0, 0.0],
            [1.0, 2.0, 0.0],
            [3.0, 3.0, 1.0],
            [4.0, 1.0, 0.0],
        ];
        let c = Nurbs {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 2.0, 2.0, 2.0, 2.0],
            poles: p.iter().map(|q| vec![q[0], q[1], q[2], 1.0]).collect(),
            rational: false,
            periodic: false,
            closed: false,
        };
        let line = |e: [f64; 3], d: [f64; 3], s: f64| [0, 1, 2].map(|k| e[k] + s * 1.5 * d[k]);
        let end = line(p[3], sub(p[3], p[2]), 0.5);
        assert!(
            close(&c.eval_continued(2.5), &end),
            "{:?}",
            c.eval_continued(2.5)
        );
        let start = line(p[0], sub(p[1], p[0]), -0.25);
        assert!(close(&c.eval_continued(-0.25), &start));
        // Inside its range the curve itself; eval stays clamped.
        assert!(close(&c.eval_continued(0.7), &c.eval(0.7)));
        assert!(close(&c.eval(2.5), &p[3]));
    }

    #[test]
    fn a_surface_continues_linearly_from_its_nearest_point() {
        // Quadratic in u, linear in v on [0, 1] x [0, 1]:
        // S = (u, v, u² + u v), Su = (1, 0, 2u + v), Sv = (0, 1, u).
        let poles: Vec<Vec<f64>> = [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.5, 0.0, 0.0],
            [0.5, 1.0, 0.5],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 2.0],
        ]
        .iter()
        .map(|q| vec![q[0], q[1], q[2], 1.0])
        .collect();
        let s = NurbsSurface {
            u_degree: 2,
            v_degree: 1,
            u_knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            v_knots: vec![0.0, 0.0, 1.0, 1.0],
            nu: 3,
            nv: 2,
            poles,
            rational: false,
            u_periodic: false,
            v_periodic: false,
            u_closed: false,
            v_closed: false,
        };
        let exact = |u: f64, v: f64| [u, v, u * u + u * v];
        assert!(close(&s.eval(0.3, 0.6), &exact(0.3, 0.6)));
        // Past u = 1 at v = 0.5: S(1, .5) + 0.4 Su(1, .5).
        let p = s.eval_continued(1.4, 0.5);
        assert!(close(&p, &[1.4, 0.5, 1.5 + 0.4 * 2.5]), "{p:?}");
        // Past both, at the corner (1, 0): S + 0.2 Su - 0.3 Sv.
        let p = s.eval_continued(1.2, -0.3);
        assert!(close(&p, &[1.2, -0.3, 1.0 + 0.2 * 2.0 - 0.3]), "{p:?}");
        assert_eq!(s.eval_continued(0.3, 0.6), s.eval(0.3, 0.6));
        // The same continuation as a NURBS surface of its own: the strips
        // and the corners alike, the surface itself within its ranges.
        let c = s.continued(0.5, 0.25).unwrap();
        assert_eq!(c.u_range(), (-0.5, 1.5));
        assert_eq!(c.v_range(), (-0.25, 1.25));
        for i in 0..=8 {
            for j in 0..=6 {
                let (u, v) = (-0.5 + 0.25 * f64::from(i), -0.25 + 0.25 * f64::from(j));
                let (a, b) = (c.eval(u, v), s.eval_continued(u, v));
                assert!(close(&a, &b), "at {u} {v}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_continued_curve_is_a_nurbs_of_its_own() {
        // A rational quadratic (a quarter circle of radius 1 on [0, 1]).
        let h = 0.5f64.sqrt();
        let c = Nurbs {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            poles: vec![
                vec![1.0, 0.0, 0.0, 1.0],
                vec![h, h, 0.0, h],
                vec![0.0, 1.0, 0.0, 1.0],
            ],
            rational: true,
            periodic: false,
            closed: false,
        };
        let k = c.continued(0.5);
        assert_eq!(k.range(), (-0.5, 1.5));
        for i in 0..=8 {
            let t = -0.5 + 0.25 * f64::from(i);
            let (a, b) = (k.eval(t), c.eval_continued(t));
            assert!(close(&a, &b), "at {t}: {a:?} {b:?}");
        }
        // Within its range the circle itself.
        let p = k.eval(0.5);
        assert!(((p[0] * p[0] + p[1] * p[1]).sqrt() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn distinct_knots_merge_repeats() {
        let (k, m) = distinct(&[0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0]);
        assert_eq!(k, vec![0.0, 0.5, 1.0]);
        assert_eq!(m, vec![3, 1, 3]);
    }
}
