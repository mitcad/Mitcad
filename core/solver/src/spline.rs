// SPDX-License-Identifier: MIT
//! Rational B-spline evaluation (Cox-de Boor recursion), generic over
//! [`Scalar`] so that residuals through a spline are differentiated exactly,
//! including with respect to the curve parameter, and over the points'
//! coordinates ([`Coords`]: the planar sketch's two, the spatial system's
//! three; the basis does not depend on them).

use crate::scalar::{Coords, Scalar};

/// Degree, knots and weights of a spline; fixed while solving.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SplineBasis {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub weights: Vec<f64>,
}

/// Curve point and derivatives at a parameter (`P` is [`crate::scalar::V2`] or
/// [`crate::scalar::V3`]).
pub(crate) struct CurveEval<P> {
    pub p: P,
    pub d1: P,
    pub d2: P,
}

impl SplineBasis {
    pub fn n_ctrl(&self) -> usize {
        self.weights.len()
    }

    /// Parameter range of the curve.
    pub fn domain(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.n_ctrl()])
    }

    /// True when the first and last `degree + 1` knots are equal, so the curve
    /// starts at the first control point tangent to the first control leg
    /// (and likewise at the end).
    pub fn is_clamped(&self) -> bool {
        let p = self.degree;
        let k = &self.knots;
        let m = k.len() - 1;
        (0..p).all(|i| k[i] == k[p]) && (0..p).all(|i| k[m - i] == k[m - p])
    }

    /// Knot span index `s` (`knots[s] <= t < knots[s + 1]`, `degree <= s < n_ctrl`).
    pub fn span(&self, t: f64) -> usize {
        let p = self.degree;
        let n = self.n_ctrl() - 1;
        if t >= self.knots[n + 1] {
            // Last non-empty span.
            let mut s = n;
            while s > p && self.knots[s] == self.knots[s + 1] {
                s -= 1;
            }
            return s;
        }
        if t <= self.knots[p] {
            let mut s = p;
            while s < n && self.knots[s] == self.knots[s + 1] {
                s += 1;
            }
            return s;
        }
        let (mut lo, mut hi) = (p, n + 1);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if t < self.knots[mid] {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        lo
    }

    /// Basis functions of degree `k` on span `s` from those of degree `k - 1`.
    fn raise<T: Scalar>(&self, s: usize, k: usize, t: T, prev: &[T]) -> Vec<T> {
        let u = &self.knots;
        let mut out = vec![T::cst(0.0); k + 1];
        for (r, o) in out.iter_mut().enumerate() {
            let i = s + r - k;
            let mut acc = T::cst(0.0);
            if r >= 1 {
                let den = u[i + k] - u[i];
                if den != 0.0 {
                    acc = acc + (t - T::cst(u[i])) * prev[r - 1].mulf(1.0 / den);
                }
            }
            if r < k {
                let den = u[i + k + 1] - u[i + 1];
                if den != 0.0 {
                    acc = acc + (T::cst(u[i + k + 1]) - t) * prev[r].mulf(1.0 / den);
                }
            }
            *o = acc;
        }
        out
    }

    /// Derivatives of the degree `k` basis functions on span `s`, given the
    /// (derivatives of the) degree `k - 1` functions `lower`.
    fn derive<T: Scalar>(&self, s: usize, k: usize, lower: &[T]) -> Vec<T> {
        let u = &self.knots;
        let mut out = vec![T::cst(0.0); k + 1];
        for (r, o) in out.iter_mut().enumerate() {
            let i = s + r - k;
            let mut acc = T::cst(0.0);
            if r >= 1 {
                let den = u[i + k] - u[i];
                if den != 0.0 {
                    acc = acc + lower[r - 1].mulf(k as f64 / den);
                }
            }
            if r < k {
                let den = u[i + k + 1] - u[i + 1];
                if den != 0.0 {
                    acc = acc - lower[r].mulf(k as f64 / den);
                }
            }
            *o = acc;
        }
        out
    }

    /// Evaluates the curve with control points `ctrl` (all of them) at `t`.
    /// `ders` is the highest derivative needed (0, 1 or 2); higher ones are
    /// zero in the result. The same code for two and three coordinates.
    pub fn eval<T: Scalar, P: Coords<T>>(&self, ctrl: &[P], t: T, ders: usize) -> CurveEval<P> {
        let p = self.degree;
        let s = self.span(t.val());
        // Basis tables of degree 0..=p.
        let mut tables: Vec<Vec<T>> = Vec::with_capacity(p + 1);
        tables.push(vec![T::cst(1.0)]);
        for k in 1..=p {
            let next = self.raise(s, k, t, &tables[k - 1]);
            tables.push(next);
        }
        let zero = T::cst(0.0);
        let n0 = &tables[p];
        let n1 = if ders >= 1 && p >= 1 {
            self.derive(s, p, &tables[p - 1])
        } else {
            vec![zero; p + 1]
        };
        let n2 = if ders >= 2 && p >= 2 {
            let lower = self.derive(s, p - 1, &tables[p - 2]);
            self.derive(s, p, &lower)
        } else {
            vec![zero; p + 1]
        };
        // Homogeneous sums A^(k) = sum N^(k) w P, W^(k) = sum N^(k) w.
        let mut a = [P::zero(); 3];
        let mut w = [zero; 3];
        for r in 0..=p {
            let i = s - p + r;
            let wi = self.weights[i];
            for (k, n) in [n0, &n1, &n2].iter().enumerate() {
                let c = n[r].mulf(wi);
                a[k] = a[k].plus(ctrl[i].times(c));
                w[k] = w[k] + c;
            }
        }
        let pt = a[0].over(w[0]);
        let d1 = a[1].minus(pt.times(w[1])).over(w[0]);
        let d2 = a[2]
            .minus(d1.times(w[1]).timesf(2.0))
            .minus(pt.times(w[2]))
            .over(w[0]);
        CurveEval { p: pt, d1, d2 }
    }

    /// The basis functions of every control point at `t` (`der` 0), or
    /// their first or second derivatives (`der` 1 or 2), for a
    /// non-rational basis: zero but on the span's `degree + 1` control
    /// points. The curve with control points `ctrl` is then the sum of
    /// `row[i] * ctrl[i]` (mitcad#2237: an interpolation's rows from one
    /// evaluation each instead of one per control point, which made a
    /// spline through a few hundred fit points take seconds).
    pub fn basis_row(&self, t: f64, der: usize) -> Vec<f64> {
        let p = self.degree;
        let s = self.span(t);
        let mut tables: Vec<Vec<f64>> = Vec::with_capacity(p + 1);
        tables.push(vec![1.0]);
        for k in 1..=p {
            let next = self.raise(s, k, t, &tables[k - 1]);
            tables.push(next);
        }
        let values = match der {
            0 => tables[p].clone(),
            1 if p >= 1 => self.derive(s, p, &tables[p - 1]),
            2 if p >= 2 => {
                let lower = self.derive(s, p - 1, &tables[p - 2]);
                self.derive(s, p, &lower)
            }
            _ => vec![0.0; p + 1],
        };
        let mut row = vec![0.0; self.n_ctrl()];
        for (r, v) in values.into_iter().enumerate() {
            row[s - p + r] = v;
        }
        row
    }

    /// Index range of the control points that influence the curve at `t`.
    pub fn support(&self, t: f64) -> std::ops::RangeInclusive<usize> {
        let s = self.span(t);
        s - self.degree..=s
    }
}

/// Clamped knot vector with uniformly spaced interior knots on [0, 1].
pub(crate) fn clamped_uniform_knots(n_ctrl: usize, degree: usize) -> Vec<f64> {
    let mut k = vec![0.0; degree + 1];
    let segments = n_ctrl - degree;
    for i in 1..segments {
        k.push(i as f64 / segments as f64);
    }
    k.extend(std::iter::repeat_n(1.0, degree + 1));
    k
}

/// Cubic interpolation through `fit` points: chord length parameters, the
/// knot vector (interior knots at the interior parameters) and control points
/// `[fit[0], h_1, ..., h_{k+1}, fit[k]]` with natural end conditions
/// (zero second derivative at both ends).
///
/// With `closed` (mitcad#783) the curve runs on from the last fit point back
/// to the first (the fit points are listed once, at least three) and is C2
/// through it: equal first and second derivatives at both ends of the
/// parameter range replace the natural end conditions. The knots stay
/// clamped, so the curve is an ordinary B-spline that starts and ends at
/// `fit[0]`: control points `[fit[0], h_1, ..., fit[0]]`, and `params` has
/// the closing point's parameter 1 last.
pub(crate) struct Interpolation<const N: usize = 2> {
    pub params: Vec<f64>,
    pub basis: SplineBasis,
    pub ctrl: Vec<[f64; N]>,
    /// The derivative `C'(t)` each fit point's own tangent asks for, by the
    /// index of its parameter in `params` (a closed spline's closing point
    /// last again); none at a point with an automatic tangent
    /// ([`interpolate_with`], mitcad#2627).
    pub targets: Vec<Option<[f64; N]>>,
    /// The total chord length the parameters are normalised by
    /// (mitcad#3619): a tangent `dC/ds` is `C'(t)` over it.
    pub total: f64,
}

pub(crate) fn interpolate<const N: usize>(
    fit: &[[f64; N]],
    closed: bool,
) -> Option<Interpolation<N>> {
    interpolate_with(fit, closed, &[])
}

/// [`interpolate`] with fit points of their own tangent (mitcad#2627):
/// `tangents[j]` is fit point `j`'s tangent `dC/ds` in the chord length
/// `s` (millimetres along the fit points' chords, so a length of one keeps
/// about the speed of an automatic tangent), none or left out for an
/// automatic one. The curve's derivative there is the tangent times the
/// total chord length, as its parameter runs from 0 to 1 over it.
///
/// An inner point with a tangent gets its knot twice: the curve is C1
/// there (its two sides aligned, with the one tangent) and C2 elsewhere,
/// so the stretches on both sides are shaped independently of each other.
/// At an end a tangent replaces the natural end condition; at a closed
/// spline's first point it replaces the periodic one (both ends of the
/// parameter range get the tangent). Without tangents this is exactly the
/// interpolation of [`interpolate`].
pub(crate) fn interpolate_with<const N: usize>(
    fit: &[[f64; N]],
    closed: bool,
    tangents: &[Option<[f64; N]>],
) -> Option<Interpolation<N>> {
    if closed && fit.len() < 3 {
        return None;
    }
    if tangents
        .iter()
        .flatten()
        .any(|d| d.iter().any(|v| !v.is_finite()))
    {
        return None;
    }
    let looped: Vec<[f64; N]>;
    let fit = if closed {
        looped = fit.iter().copied().chain(fit.first().copied()).collect();
        &looped[..]
    } else {
        fit
    };
    let k = fit.len().checked_sub(1).filter(|&k| k >= 1)?;
    let mut params = vec![0.0];
    let mut total = 0.0;
    for w in fit.windows(2) {
        total += (0..N)
            .map(|c| (w[1][c] - w[0][c]).powi(2))
            .sum::<f64>()
            .sqrt();
        params.push(total);
    }
    if total <= 0.0 {
        return None;
    }
    for t in &mut params {
        *t /= total;
    }
    for w in params.windows(2) {
        if w[1] - w[0] <= 1e-12 {
            return None;
        }
    }
    // The wanted derivatives in the curve's parameter, by parameter index;
    // the closing point of a closed spline has its first point's.
    let targets: Vec<Option<[f64; N]>> = (0..=k)
        .map(|j| {
            let i = if closed && j == k { 0 } else { j };
            tangents
                .get(i)
                .copied()
                .flatten()
                .map(|d| d.map(|v| v * total))
        })
        .collect();
    let p = 3;
    let mut knots = vec![0.0; p + 1];
    for (j, &t) in params.iter().enumerate().take(k).skip(1) {
        knots.push(t);
        if targets[j].is_some() {
            knots.push(t);
        }
    }
    knots.extend(std::iter::repeat_n(1.0, p + 1));
    let n_ctrl = knots.len() - p - 1;
    let basis = SplineBasis {
        degree: p,
        knots,
        weights: vec![1.0; n_ctrl],
    };
    // Linear system in all control points: rows are the end points, the
    // interior fit points and the two natural (or periodic) end conditions.
    let mut rows: Vec<(Vec<f64>, [f64; N])> = Vec::new();
    let unit = |i: usize| {
        let mut v = vec![0.0; n_ctrl];
        v[i] = 1.0;
        v
    };
    rows.push((unit(0), fit[0]));
    rows.push((unit(n_ctrl - 1), fit[k]));
    // The basis is non-rational (all weights 1): a row is the basis
    // functions (or their derivatives) themselves.
    let basis_row = |t: f64, der: usize| basis.basis_row(t, der);
    for (j, &t) in params.iter().enumerate().take(k).skip(1) {
        rows.push((basis_row(t, 0), fit[j]));
        if let Some(d) = targets[j] {
            rows.push((basis_row(t, 1), d));
        }
    }
    if closed && let Some(d) = targets[0] {
        // The first point's own tangent at both ends.
        rows.push((basis_row(0.0, 1), d));
        rows.push((basis_row(1.0, 1), d));
    } else if closed {
        // The same first and second derivative at both ends.
        for der in [1, 2] {
            let row = basis_row(0.0, der)
                .iter()
                .zip(basis_row(1.0, der))
                .map(|(a, b)| a - b)
                .collect();
            rows.push((row, [0.0; N]));
        }
    } else {
        for (j, t) in [(0, 0.0), (k, 1.0)] {
            match targets[j] {
                Some(d) => rows.push((basis_row(t, 1), d)),
                None => rows.push((basis_row(t, 2), [0.0; N])),
            }
        }
    }
    let mut a: Vec<Vec<f64>> = rows.iter().map(|r| r.0.clone()).collect();
    let mut b: Vec<[f64; N]> = rows.iter().map(|r| r.1).collect();
    let ctrl = solve_dense(&mut a, &mut b)?;
    Some(Interpolation {
        params,
        basis,
        ctrl,
        targets,
        total,
    })
}

/// Gaussian elimination with partial pivoting for a small square system with
/// `N` right-hand sides (one per coordinate).
fn solve_dense<const N: usize>(a: &mut [Vec<f64>], b: &mut [[f64; N]]) -> Option<Vec<[f64; N]>> {
    let n = a.len();
    for c in 0..n {
        let piv = (c..n).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[piv][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, piv);
        b.swap(c, piv);
        let (top, rest) = a.split_at_mut(c + 1);
        let pivot_row = &top[c];
        for (k, row) in rest.iter_mut().enumerate() {
            let r = c + 1 + k;
            let f = row[c] / pivot_row[c];
            if f != 0.0 {
                for (x, &p) in row[c..n].iter_mut().zip(&pivot_row[c..n]) {
                    *x -= f * p;
                }
                let bc = b[c];
                for (x, &v) in b[r].iter_mut().zip(&bc) {
                    *x -= f * v;
                }
            }
        }
    }
    let mut x = vec![[0.0; N]; n];
    for c in (0..n).rev() {
        let mut s = b[c];
        for k in c + 1..n {
            for (sd, &xd) in s.iter_mut().zip(&x[k]) {
                *sd -= a[c][k] * xd;
            }
        }
        x[c] = s.map(|v| v / a[c][c]);
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scalar::{Dual, V2, V3};

    fn pts(c: &[[f64; 2]]) -> Vec<V2<f64>> {
        c.iter().map(|p| V2::new(p[0], p[1])).collect()
    }

    #[test]
    fn bezier_matches_bernstein() {
        let b = SplineBasis {
            degree: 3,
            knots: clamped_uniform_knots(4, 3),
            weights: vec![1.0; 4],
        };
        let c = [[0.0, 0.0], [1.0, 2.0], [3.0, 2.0], [4.0, 0.0]];
        let t = 0.3;
        let e = b.eval(&pts(&c), t, 2);
        let s = 1.0 - t;
        let bern = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
        let x: f64 = (0..4).map(|i| bern[i] * c[i][0]).sum();
        let y: f64 = (0..4).map(|i| bern[i] * c[i][1]).sum();
        assert!((e.p.x - x).abs() < 1e-12 && (e.p.y - y).abs() < 1e-12);
        // Derivatives against finite differences.
        let h = 1e-5;
        let ep = b.eval(&pts(&c), t + h, 0).p;
        let em = b.eval(&pts(&c), t - h, 0).p;
        assert!((e.d1.x - (ep.x - em.x) / (2.0 * h)).abs() < 1e-7);
        assert!((e.d2.y - (ep.y - 2.0 * e.p.y + em.y) / (h * h)).abs() < 1e-3);
        // End tangent along the first control leg.
        let e0 = b.eval(&pts(&c), 0.0, 1);
        assert!((e0.d1.x - 3.0).abs() < 1e-12 && (e0.d1.y - 6.0).abs() < 1e-12);
    }

    #[test]
    fn rational_derivatives_match_finite_differences() {
        let b = SplineBasis {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0],
            weights: vec![1.0, 0.7, 1.6, 1.0],
        };
        let c = [[0.0, 0.0], [1.0, 2.0], [3.0, 2.5], [4.0, 0.0]];
        for &t in &[0.1, 0.39, 0.41, 0.8] {
            let h = 1e-5;
            let e = b.eval(&pts(&c), t, 2);
            let ep = b.eval(&pts(&c), t + h, 1);
            let em = b.eval(&pts(&c), t - h, 1);
            assert!((e.d1.x - (ep.p.x - em.p.x) / (2.0 * h)).abs() < 1e-6);
            assert!((e.d2.y - (ep.d1.y - em.d1.y) / (2.0 * h)).abs() < 1e-5);
            // Dual numbers carry the parameter derivative too.
            let cd: Vec<V2<Dual>> = c
                .iter()
                .map(|p| V2::new(Dual::var(p[0], None), Dual::var(p[1], None)))
                .collect();
            let ed = b.eval(&cd, Dual::var(t, Some(0)), 0);
            assert!((ed.p.x.d[0] - e.d1.x).abs() < 1e-10);
        }
    }

    #[test]
    fn interpolation_passes_through_points() {
        let fit = [[0.0, 0.0], [10.0, 5.0], [20.0, 0.0], [30.0, 8.0]];
        let it = interpolate(&fit, false).expect("interpolates");
        let c = pts(&it.ctrl);
        for (j, &t) in it.params.iter().enumerate() {
            let e = it.basis.eval(&c, t, 2);
            assert!((e.p.x - fit[j][0]).abs() < 1e-9 && (e.p.y - fit[j][1]).abs() < 1e-9);
        }
        let e0 = it.basis.eval(&c, 0.0, 2);
        assert!(e0.d2.x.abs() < 1e-9 && e0.d2.y.abs() < 1e-9);
    }

    #[test]
    fn closed_interpolation_is_c2_through_the_first_point() {
        let fit = [[0.0, 0.0], [20.0, -5.0], [30.0, 10.0], [5.0, 18.0]];
        let it = interpolate(&fit, true).expect("interpolates");
        assert_eq!(it.params.len(), fit.len() + 1);
        assert_eq!(it.ctrl.len(), fit.len() + 3);
        let (first, last) = (it.ctrl[0], it.ctrl[it.ctrl.len() - 1]);
        assert!((first[0] - last[0]).abs() < 1e-9 && (first[1] - last[1]).abs() < 1e-9);
        assert!(it.basis.is_clamped());
        let c = pts(&it.ctrl);
        for (j, &t) in it.params.iter().enumerate() {
            let e = it.basis.eval(&c, t, 0);
            let f = fit[j % fit.len()];
            assert!((e.p.x - f[0]).abs() < 1e-9 && (e.p.y - f[1]).abs() < 1e-9);
        }
        let (e0, e1) = (it.basis.eval(&c, 0.0, 2), it.basis.eval(&c, 1.0, 2));
        assert!((e0.d1.x - e1.d1.x).abs() < 1e-9 && (e0.d1.y - e1.d1.y).abs() < 1e-9);
        assert!((e0.d2.x - e1.d2.x).abs() < 1e-9 && (e0.d2.y - e1.d2.y).abs() < 1e-9);
        // A closed curve needs three points.
        assert!(interpolate(&fit[..2], true).is_none());
    }

    /// Fit points with their own tangent (mitcad#2627): the curve passes
    /// through every fit point with that tangent (times the chord length,
    /// the parameter running from 0 to 1 over it), C1 at an inner one (its
    /// knot twice), natural at an end without one; without tangents it is
    /// the plain interpolation.
    #[test]
    fn interpolation_keeps_fit_points_own_tangents() {
        let fit: [[f64; 2]; 4] = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];
        let chord: f64 = fit
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        let tangents = [Some([1.0, 0.0]), None, Some([0.0, -2.0]), None];
        let it = interpolate_with(&fit, false, &tangents).expect("interpolates");
        assert_eq!(it.ctrl.len(), fit.len() + 3);
        assert_eq!(it.basis.knots.len(), 4 + 3 + 4);
        let c = pts(&it.ctrl);
        for (j, &t) in it.params.iter().enumerate() {
            let e = it.basis.eval(&c, t, 2);
            assert!((e.p.x - fit[j][0]).abs() < 1e-9 && (e.p.y - fit[j][1]).abs() < 1e-9);
            match tangents[j] {
                Some(d) => {
                    assert!((e.d1.x - d[0] * chord).abs() < 1e-9, "{j}");
                    assert!((e.d1.y - d[1] * chord).abs() < 1e-9, "{j}");
                }
                None if j == fit.len() - 1 => {
                    assert!(e.d2.x.abs() < 1e-9 && e.d2.y.abs() < 1e-9);
                }
                None => {}
            }
        }
        // C1 through the inner point with its tangent: the same derivative
        // just before it as at it.
        let t = it.params[2];
        let (before, at) = (it.basis.eval(&c, t - 1e-9, 1), it.basis.eval(&c, t, 1));
        assert!((before.d1.x - at.d1.x).abs() < 1e-5 && (before.d1.y - at.d1.y).abs() < 1e-5);
        // Without tangents: the plain interpolation.
        let plain = interpolate(&fit, false).expect("interpolates");
        let none = interpolate_with(&fit, false, &[None; 4]).expect("interpolates");
        assert_eq!(plain.ctrl, none.ctrl);
        assert_eq!(plain.basis.knots, none.basis.knots);
        // A closed one with a tangent at its first point has it at both
        // ends of its parameter range.
        let it = interpolate_with(&fit, true, &[Some([0.5, -1.0])]).expect("closed");
        let c = pts(&it.ctrl);
        let total = chord + (fit[3][0] - fit[0][0]).hypot(fit[3][1] - fit[0][1]);
        for t in [0.0, 1.0] {
            let e = it.basis.eval(&c, t, 1);
            assert!((e.d1.x - 0.5 * total).abs() < 1e-9 && (e.d1.y + total).abs() < 1e-9);
        }
        // Not finite: refused.
        assert!(interpolate_with(&fit, false, &[Some([f64::NAN, 0.0])]).is_none());
    }

    /// The generalized evaluation (mitcad#1542): three coordinates by the
    /// same basis, x and y exactly as the planar evaluation gives them.
    #[test]
    fn three_coordinates_use_the_same_basis() {
        let b = SplineBasis {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0],
            weights: vec![1.0, 0.7, 1.6, 1.0],
        };
        let c = [
            [0.0, 0.0, 1.0],
            [1.0, 2.0, -1.0],
            [3.0, 2.5, 4.0],
            [4.0, 0.0, 2.0],
        ];
        let c2: Vec<V2<f64>> = c.iter().map(|p| V2::new(p[0], p[1])).collect();
        let cz: Vec<V2<f64>> = c.iter().map(|p| V2::new(p[2], 0.0)).collect();
        let c3: Vec<V3<f64>> = c.iter().map(|p| V3::new(p[0], p[1], p[2])).collect();
        for &t in &[0.0, 0.2, 0.4, 0.75, 1.0] {
            let (e2, ez, e3) = (b.eval(&c2, t, 2), b.eval(&cz, t, 2), b.eval(&c3, t, 2));
            for (a, p, q) in [
                (e3.p, e2.p, ez.p),
                (e3.d1, e2.d1, ez.d1),
                (e3.d2, e2.d2, ez.d2),
            ] {
                assert_eq!([a.x, a.y, a.z], [p.x, p.y, q.x]);
            }
        }
        // Interpolation in three coordinates passes through the points.
        let fit3 = [
            [0.0, 0.0, 0.0],
            [10.0, 5.0, 3.0],
            [20.0, 0.0, -2.0],
            [30.0, 8.0, 1.0],
        ];
        let it = interpolate(&fit3, false).expect("interpolates");
        let cp: Vec<V3<f64>> = it.ctrl.iter().map(|p| V3::new(p[0], p[1], p[2])).collect();
        for (j, &t) in it.params.iter().enumerate() {
            let e = it.basis.eval(&cp, t, 0);
            assert!((0..3).all(|k| (e.p.get(k) - fit3[j][k]).abs() < 1e-9));
        }
        // A natural end: no bending at the start.
        let e0 = it.basis.eval(&cp, 0.0, 2);
        assert!((0..3).all(|k| e0.d2.get(k).abs() < 1e-6));
        // In the plane z = 0 it is the planar interpolation.
        let flat = [[0.0, 0.0], [10.0, 5.0], [20.0, 0.0], [30.0, 8.0]];
        let flat3 = flat.map(|p| [p[0], p[1], 0.0]);
        let (a, b) = (
            interpolate(&flat, false).expect("planar"),
            interpolate(&flat3, false).expect("spatial"),
        );
        assert_eq!(a.params, b.params);
        assert_eq!(a.basis, b.basis);
        for (p, q) in a.ctrl.iter().zip(&b.ctrl) {
            assert_eq!([p[0], p[1], 0.0], *q);
        }
    }

    /// A basis row is what the curve gives with one control point at 1
    /// and the others at 0 (mitcad#2237), and a long interpolation passes
    /// through its points.
    #[test]
    fn basis_rows_are_unit_curves() {
        let b = SplineBasis {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 0.2, 0.45, 0.7, 1.0, 1.0, 1.0, 1.0],
            weights: vec![1.0; 7],
        };
        for &t in &[0.0, 0.1, 0.2, 0.33, 0.69, 0.95, 1.0] {
            for der in 0..=2 {
                let row = b.basis_row(t, der);
                for (i, value) in row.iter().enumerate() {
                    let ctrl: Vec<V2<f64>> = (0..7)
                        .map(|j| V2::new(if j == i { 1.0 } else { 0.0 }, 0.0))
                        .collect();
                    let e = b.eval(&ctrl, t, der);
                    let want = [e.p.x, e.d1.x, e.d2.x][der];
                    assert!((value - want).abs() < 1e-9, "t {t} der {der} i {i}");
                }
            }
        }
        let fit: Vec<[f64; 2]> = (0..200)
            .map(|i| {
                let t = f64::from(i) * 0.05;
                [10.0 * t.cos() + t, 10.0 * t.sin()]
            })
            .collect();
        let it = interpolate(&fit, false).expect("interpolates");
        let cp = pts(&it.ctrl);
        for (j, &t) in it.params.iter().enumerate() {
            let e = it.basis.eval(&cp, t, 0);
            assert!((e.p.x - fit[j][0]).abs() < 1e-7 && (e.p.y - fit[j][1]).abs() < 1e-7);
        }
    }
}
