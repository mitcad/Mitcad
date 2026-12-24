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
use std::rc::Rc;

use crate::read::{NodeMap, NodeRef, XtFile};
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

/// The most poles one evaluation without allocation takes: the order of
/// the highest degree the reader accepts (25). Higher ones (none read) are
/// evaluated by [`de_boor`].
const MAX_ORDER: usize = 26;
/// The order of the triangles evaluated in less stack (degrees up to 7, the
/// files' usual ones).
const SMALL_ORDER: usize = 8;

/// The knot span of `t` among `n` poles of degree `p` (`p < n`): the
/// largest k in `[p, n - 1]` with `knots[k] <= t`, else p, by bisection.
/// The same span as a scan from p up (mitcad#4516: a surface of hundreds
/// of spans scanned them all on each of its millions of evaluations).
fn span_of(knots: &[f64], p: usize, n: usize, t: f64) -> usize {
    let below = knots[..n].partition_point(|&x| x <= t);
    below.saturating_sub(1).clamp(p, n - 1)
}

/// De Boor's triangle on `d[..=p]`, the homogeneous poles `k - p..=k` of
/// the knot span k: the point at `t` is left in `d[p]`. The arithmetic of
/// [`de_boor`] in the same order (the same values to the last bit), on the
/// stack: the exact intersections evaluate surfaces millions of times, and
/// the allocations of each evaluation took most of a part's reading time
/// (mitcad#4516).
fn de_boor_in<const W: usize>(p: usize, knots: &[f64], k: usize, d: &mut [[f64; W]], t: f64) {
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = k + j - p;
            let denom = knots[i + p + 1 - r] - knots[i];
            let a = if denom.abs() < 1e-300 {
                0.0
            } else {
                (t - knots[i]) / denom
            };
            let prev = d[j - 1];
            for (x, q) in d[j].iter_mut().zip(prev) {
                *x = (1.0 - a) * q + a * *x;
            }
        }
    }
}

/// The values and the first and second derivatives (`ders[0..3]`) at `t`
/// of the `p + 1` B-spline basis functions of degree p (`p < N`) that are
/// not zero in the knot span k: those of the poles `k - p..=k`
/// (The NURBS Book's algorithm A2.3). None where the span's knots give a
/// zero difference (no such span on a valid knot vector).
fn basis_derivatives<const N: usize>(
    p: usize,
    knots: &[f64],
    k: usize,
    t: f64,
    ders: &mut [[f64; N]; 3],
) -> Option<()> {
    if k < p || k + p >= knots.len() || p >= N {
        return None;
    }
    // ndu[j][r] (r < j): the knot differences; ndu[r][j] (r <= j): the
    // basis functions of degree j.
    let mut ndu = [[0.0; N]; N];
    let mut left = [0.0; N];
    let mut right = [0.0; N];
    ndu[0][0] = 1.0;
    for j in 1..=p {
        left[j] = t - knots[k + 1 - j];
        right[j] = knots[k + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            ndu[j][r] = right[r + 1] + left[j - r];
            if ndu[j][r] == 0.0 || !ndu[j][r].is_finite() {
                return None;
            }
            let temp = ndu[r][j - 1] / ndu[j][r];
            ndu[r][j] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        ndu[j][j] = saved;
    }
    *ders = [[0.0; N]; 3];
    for j in 0..=p {
        ders[0][j] = ndu[j][p];
    }
    let n = p.min(2);
    let mut a = [[0.0; N]; 2];
    for r in 0..=p {
        let (mut s1, mut s2) = (0, 1);
        a[0][0] = 1.0;
        for kk in 1..=n {
            let mut d = 0.0;
            let pk = p - kk;
            if r >= kk {
                let rk = r - kk;
                a[s2][0] = a[s1][0] / ndu[pk + 1][rk];
                d = a[s2][0] * ndu[rk][pk];
            }
            // j from max(1, kk - r) to min(kk - 1, p - r).
            let j1 = if r + 1 >= kk { 1 } else { kk - r };
            let j2 = if r <= pk + 1 { kk - 1 } else { p - r };
            for j in j1..=j2 {
                let i = r + j - kk;
                a[s2][j] = (a[s1][j] - a[s1][j - 1]) / ndu[pk + 1][i];
                d += a[s2][j] * ndu[i][pk];
            }
            if r <= pk {
                a[s2][kk] = -a[s1][kk - 1] / ndu[pk + 1][r];
                d += a[s2][kk] * ndu[r][pk];
            }
            ders[kk][r] = d;
            std::mem::swap(&mut s1, &mut s2);
        }
    }
    let mut factor = p as f64;
    for (kk, row) in ders.iter_mut().enumerate().take(n + 1).skip(1) {
        for x in row.iter_mut().take(p + 1) {
            *x *= factor;
        }
        factor *= (p - kk) as f64;
    }
    Some(())
}

/// A surface's point and its first and second derivatives along its
/// parameters at a point of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfaceDerivatives {
    pub s: [f64; 3],
    pub su: [f64; 3],
    pub sv: [f64; 3],
    pub suu: [f64; 3],
    pub suv: [f64; 3],
    pub svv: [f64; 3],
}

impl SurfaceDerivatives {
    /// The natural unit normal (Su x Sv), None where it vanishes (a
    /// collapsed edge or a pole of the parameters).
    pub(crate) fn normal(&self) -> Option<[f64; 3]> {
        let n = cross(self.su, self.sv);
        let len = dot(n, n).sqrt();
        let scale_of = dot(self.su, self.su).sqrt() * dot(self.sv, self.sv).sqrt();
        (len > 1e-12 * scale_of && len.is_finite()).then(|| scale(n, 1.0 / len))
    }
}

/// De Boor's evaluation of homogeneous poles at `t`.
fn de_boor(degree: usize, knots: &[f64], poles: &[Vec<f64>], t: f64) -> Vec<f64> {
    let n = poles.len();
    let p = degree.min(n.saturating_sub(1));
    let k = span_of(knots, p, n, t);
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

    /// [`Nurbs::eval`] without allocating, for poles of `W` values (`W - 1`
    /// coordinates and the weight): the coordinates in the first `W - 1`
    /// entries, the same values to the last bit. None for poles of another
    /// width or a degree past [`MAX_ORDER`] (then [`Nurbs::eval`]).
    fn eval_fixed<const W: usize>(&self, t: f64) -> Option<[f64; W]> {
        let (a, b) = self.range();
        let t = if self.periodic && b > a && !(a..=b).contains(&t) {
            a + (t - a).rem_euclid(b - a)
        } else {
            t
        };
        let t = t.clamp(a, b);
        let n = self.poles.len();
        let p = self.degree.min(n.saturating_sub(1));
        if n == 0 {
            return None;
        }
        let k = span_of(&self.knots, p, n, t);
        let mut h = if p < SMALL_ORDER {
            self.triangle::<W, SMALL_ORDER>(p, k, t)?
        } else if p < MAX_ORDER {
            self.triangle::<W, MAX_ORDER>(p, k, t)?
        } else {
            return None;
        };
        let w = h[W - 1];
        let w = if w.abs() < 1e-300 { 1.0 } else { w };
        for x in &mut h[..W - 1] {
            *x /= w;
        }
        Some(h)
    }

    /// De Boor's triangle of the span k (degree p) at t in `N` poles of the
    /// stack: the homogeneous point.
    fn triangle<const W: usize, const N: usize>(
        &self,
        p: usize,
        k: usize,
        t: f64,
    ) -> Option<[f64; W]> {
        let mut d = [[0.0; W]; N];
        for (j, pole) in self.poles[k - p..=k].iter().enumerate() {
            d[j] = <[f64; W]>::try_from(pole.as_slice()).ok()?;
        }
        de_boor_in(p, &self.knots, k, &mut d[..=p], t);
        Some(d[p])
    }

    /// The point at `t` of a curve in 3D, without allocating where it can
    /// ([`Nurbs::eval`]'s values); None when the curve is not in 3D.
    pub(crate) fn point(&self, t: f64) -> Option<[f64; 3]> {
        if let Some(h) = self.eval_fixed::<4>(t) {
            return Some([h[0], h[1], h[2]]);
        }
        let p = self.eval(t);
        (p.len() >= 3).then(|| [p[0], p[1], p[2]])
    }

    /// The point at `t` of a curve in 2D (an SP-curve's parameters), without
    /// allocating where it can ([`Nurbs::eval`]'s values); None when the
    /// curve is not in 2D or 3D.
    pub(crate) fn point_2d(&self, t: f64) -> Option<[f64; 2]> {
        if let Some(h) = self.eval_fixed::<3>(t) {
            return Some([h[0], h[1]]);
        }
        let p = self.eval(t);
        (p.len() >= 2).then(|| [p[0], p[1]])
    }

    /// [`Nurbs::eval_continued`] of a curve in 3D, without allocating where
    /// it can (the same values); None when the curve is not in 3D.
    pub(crate) fn point_continued(&self, t: f64) -> Option<[f64; 3]> {
        let (a, b) = self.range();
        if self.periodic || b <= a || (a..=b).contains(&t) {
            return self.point(t);
        }
        let (e, h) = if t < a {
            (a, 1e-6 * (b - a))
        } else {
            (b, -1e-6 * (b - a))
        };
        let (p0, p1, p2) = (self.point(e)?, self.point(e + h)?, self.point(e + 2.0 * h)?);
        Some([0, 1, 2].map(|k| {
            let d = (-3.0 * p0[k] + 4.0 * p1[k] - p2[k]) / (2.0 * h);
            p0[k] + (t - e) * d
        }))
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
        let k = span_of(&self.u_knots, p, self.nu, u);
        if let Some(point) = self.eval_on_stack(p, k, u, v) {
            return point;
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

    /// [`NurbsSurface::eval`] at (u, v) within the ranges, u in the knot
    /// span k of degree p, on the stack: the rows of the span along v, then
    /// those points along u, in [`de_boor`]'s arithmetic (the same values to
    /// the last bit). None where a pole is not 3D homogeneous or a degree
    /// lies past [`MAX_ORDER`] (then the allocating evaluation).
    fn eval_on_stack(&self, p: usize, k: usize, u: f64, v: f64) -> Option<[f64; 3]> {
        let q = self.v_degree.min(self.nv.saturating_sub(1));
        if self.nv == 0 {
            return None;
        }
        // Triangles of the common degrees (up to 7) in less stack to clear.
        if p < SMALL_ORDER && q < SMALL_ORDER {
            self.eval_in::<SMALL_ORDER>([p, q], k, u, v)
        } else if p < MAX_ORDER && q < MAX_ORDER {
            self.eval_in::<MAX_ORDER>([p, q], k, u, v)
        } else {
            None
        }
    }

    /// [`NurbsSurface::eval_on_stack`] in triangles of `N` poles (more
    /// than both degrees).
    fn eval_in<const N: usize>(
        &self,
        [p, q]: [usize; 2],
        k: usize,
        u: f64,
        v: f64,
    ) -> Option<[f64; 3]> {
        let kv = span_of(&self.v_knots, q, self.nv, v);
        let mut col = [[0.0; 4]; N];
        let mut row = [[0.0; 4]; N];
        for (c, iu) in (k - p..=k).enumerate() {
            let poles = &self.poles[iu * self.nv + kv - q..=iu * self.nv + kv];
            for (j, pole) in poles.iter().enumerate() {
                row[j] = <[f64; 4]>::try_from(pole.as_slice()).ok()?;
            }
            de_boor_in(q, &self.v_knots, kv, &mut row[..=q], v);
            col[c] = row[q];
        }
        de_boor_in(p, &self.u_knots, k, &mut col[..=p], u);
        let h = col[p];
        let w = if h[3].abs() < 1e-300 { 1.0 } else { h[3] };
        Some([h[0] / w, h[1] / w, h[2] / w])
    }

    /// The point and its first and second derivatives at (u, v) within the
    /// ranges (a periodic parameter wrapped into its range as
    /// [`NurbsSurface::eval`] does), from the basis functions' derivatives
    /// on the span's poles and, for a rational surface, the quotient rule.
    /// The point is [`NurbsSurface::eval`]'s within rounding. None past a
    /// range that is not periodic (the continuation there is linear,
    /// [`NurbsSurface::eval_continued`]), on a degenerate span, a pole not 3D
    /// homogeneous or a degree past [`MAX_ORDER`]. For the feet of points
    /// (`crate::exact`): one evaluation of these in place of the nine
    /// points and four more for the normal that the differences took
    /// (mitcad#4610).
    pub(crate) fn derivatives(&self, u: f64, v: f64) -> Option<SurfaceDerivatives> {
        let wrap = |t: f64, (a, b): (f64, f64), periodic: bool| {
            if periodic && b > a {
                Some(a + (t - a).rem_euclid(b - a))
            } else {
                (a..=b).contains(&t).then_some(t)
            }
        };
        let u = wrap(u, self.u_range(), self.u_periodic)?;
        let v = wrap(v, self.v_range(), self.v_periodic)?;
        if self.nu == 0 || self.nv == 0 {
            return None;
        }
        let p = self.u_degree.min(self.nu - 1);
        let q = self.v_degree.min(self.nv - 1);
        if p < SMALL_ORDER && q < SMALL_ORDER {
            self.derivatives_in::<SMALL_ORDER>([p, q], u, v)
        } else if p < MAX_ORDER && q < MAX_ORDER {
            self.derivatives_in::<MAX_ORDER>([p, q], u, v)
        } else {
            None
        }
    }

    /// [`NurbsSurface::derivatives`] with arrays of `N` (more than both
    /// degrees).
    fn derivatives_in<const N: usize>(
        &self,
        [p, q]: [usize; 2],
        u: f64,
        v: f64,
    ) -> Option<SurfaceDerivatives> {
        let ku = span_of(&self.u_knots, p, self.nu, u);
        let kv = span_of(&self.v_knots, q, self.nv, v);
        let mut bu = [[0.0; N]; 3];
        let mut bv = [[0.0; N]; 3];
        basis_derivatives(p, &self.u_knots, ku, u, &mut bu)?;
        basis_derivatives(q, &self.v_knots, kv, v, &mut bv)?;
        // a[i][j]: the homogeneous derivative of order i along u and j
        // along v (i + j <= 2); each row of the span first along v.
        let mut a = [[[0.0; 4]; 3]; 3];
        for (c, iu) in (ku - p..=ku).enumerate() {
            let mut along_v = [[0.0; 4]; 3];
            let first = iu * self.nv + kv - q;
            for (j, pole) in self.poles.get(first..=first + q)?.iter().enumerate() {
                let pole = <[f64; 4]>::try_from(pole.as_slice()).ok()?;
                for (d, row) in along_v.iter_mut().enumerate() {
                    for (x, w) in row.iter_mut().zip(pole) {
                        *x += bv[d][j] * w;
                    }
                }
            }
            for (i, row) in a.iter_mut().enumerate() {
                for (j, x) in row.iter_mut().enumerate().take(3 - i) {
                    for (y, w) in x.iter_mut().zip(along_v[j]) {
                        *y += bu[i][c] * w;
                    }
                }
            }
        }
        let w = a[0][0][3];
        if w.abs() < 1e-300 {
            return None;
        }
        let part = |h: [f64; 4]| [h[0], h[1], h[2]];
        let s = scale(part(a[0][0]), 1.0 / w);
        let (wu, wv) = (a[1][0][3], a[0][1][3]);
        let (wuu, wuv, wvv) = (a[2][0][3], a[1][1][3], a[0][2][3]);
        let su = scale(sub(part(a[1][0]), scale(s, wu)), 1.0 / w);
        let sv = scale(sub(part(a[0][1]), scale(s, wv)), 1.0 / w);
        let suu = scale(
            sub(sub(part(a[2][0]), scale(su, 2.0 * wu)), scale(s, wuu)),
            1.0 / w,
        );
        let suv = scale(
            sub(
                sub(sub(part(a[1][1]), scale(su, wv)), scale(sv, wu)),
                scale(s, wuv),
            ),
            1.0 / w,
        );
        let svv = scale(
            sub(sub(part(a[0][2]), scale(sv, 2.0 * wv)), scale(s, wvv)),
            1.0 / w,
        );
        let out = SurfaceDerivatives {
            s,
            su,
            sv,
            suu,
            suv,
            svv,
        };
        [s, su, sv, suu, suv, svv]
            .iter()
            .all(|x| x.iter().all(|c| c.is_finite()))
            .then_some(out)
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

    /// The point and first and second derivatives at (u, v) of the surface
    /// as [`NurbsSurface::eval_continued`] continues it: within the ranges
    /// [`NurbsSurface::derivatives`]; past one range (a strip along an
    /// end) those of `S(c, v) + (u - c) D(v)`, D the one-sided difference
    /// across the end that the continuation takes, from the derivatives at
    /// that difference's three points (D's derivatives along the end are
    /// the same difference of theirs); past both (a corner) the tangent
    /// plane's, its second derivatives zero. The point is
    /// `eval_continued`'s within rounding. None where `derivatives` gives
    /// none at those points (a degenerate range or span). In place of the
    /// differences of nine continued points, each up to five evaluations,
    /// whose second derivatives were the rounding's noise at their step: a
    /// foot's search there stalled, an offset's foot then searched on the
    /// offset itself, and the feet on the spines of blends whose supports
    /// end before the blend took most of three parts' reading
    /// (mitcad#4693).
    pub(crate) fn derivatives_continued(&self, u: f64, v: f64) -> Option<SurfaceDerivatives> {
        if let Some(d) = self.derivatives(u, v) {
            return Some(d);
        }
        // The parameter within its range and the step into it, as
        // `eval_continued` takes them.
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
        // `eval_continued`'s one-sided difference of second order.
        let across = |s0: [f64; 3], s1: [f64; 3], s2: [f64; 3], h: f64| {
            [0, 1, 2].map(|k| (-3.0 * s0[k] + 4.0 * s1[k] - s2[k]) / (2.0 * h))
        };
        let zero = [0.0; 3];
        let out = match (hu != 0.0, hv != 0.0) {
            (true, false) => {
                let d0 = self.derivatives(cu, v)?;
                let d1 = self.derivatives(cu + hu, v)?;
                let d2 = self.derivatives(cu + 2.0 * hu, v)?;
                let by = u - cu;
                let d = across(d0.s, d1.s, d2.s, hu);
                let dv = across(d0.sv, d1.sv, d2.sv, hu);
                let dvv = across(d0.svv, d1.svv, d2.svv, hu);
                SurfaceDerivatives {
                    s: add(d0.s, scale(d, by)),
                    su: d,
                    sv: add(d0.sv, scale(dv, by)),
                    suu: zero,
                    suv: dv,
                    svv: add(d0.svv, scale(dvv, by)),
                }
            }
            (false, true) => {
                let d0 = self.derivatives(u, cv)?;
                let d1 = self.derivatives(u, cv + hv)?;
                let d2 = self.derivatives(u, cv + 2.0 * hv)?;
                let by = v - cv;
                let d = across(d0.s, d1.s, d2.s, hv);
                let du = across(d0.su, d1.su, d2.su, hv);
                let duu = across(d0.suu, d1.suu, d2.suu, hv);
                SurfaceDerivatives {
                    s: add(d0.s, scale(d, by)),
                    su: add(d0.su, scale(du, by)),
                    sv: d,
                    suu: add(d0.suu, scale(duu, by)),
                    suv: du,
                    svv: zero,
                }
            }
            (true, true) => {
                let at = |a: f64, b: f64| self.derivatives(a, b).map(|d| d.s);
                let s = at(cu, cv)?;
                let du = across(s, at(cu + hu, cv)?, at(cu + 2.0 * hu, cv)?, hu);
                let dv = across(s, at(cu, cv + hv)?, at(cu, cv + 2.0 * hv)?, hv);
                SurfaceDerivatives {
                    s: add(add(s, scale(du, u - cu)), scale(dv, v - cv)),
                    su: du,
                    sv: dv,
                    suu: zero,
                    suv: zero,
                    svv: zero,
                }
            }
            (false, false) => return None,
        };
        [out.s, out.su, out.sv, out.suu, out.suv, out.svv]
            .iter()
            .all(|x| x.iter().all(|c| c.is_finite()))
            .then_some(out)
    }

    /// The surface clamped and continued by `by_u` and `by_v` (in its
    /// parameters) past both ends of its ranges, exactly as
    /// [`NurbsSurface::eval_continued`] evaluates it: one more span at each
    /// end of a range that is not periodic, joined at a knot of multiplicity
    /// the degree, whose poles go on linearly along the derivative across
    /// the end (`S(e, v) + (u - e) Su(e, v)`: Su's poles there are the end
    /// rows' differences), and in the corners the tangent plane of the
    /// corner (`S(c) + du Su(c) + dv Sv(c)`). Over its ranges the surface is
    /// unchanged. A rational surface goes on so in its homogeneous poles:
    /// across an end each of its points then runs along the same tangent
    /// line as the file's (in a corner in the same tangent plane, both steps
    /// scaled alike), only its parameters there differ, so the surface is
    /// the same set of points; as far as its weights stay at least half
    /// the end's, at most `by_u` and `by_v` (mitcad#2930: the rounded
    /// corners of a public test part, whose fillets' walk stopped 0.03 mm
    /// short where these surfaces end). None for a surface of fewer than
    /// two rows or columns.
    pub fn continued(&self, by_u: f64, by_v: f64) -> Option<NurbsSurface> {
        let c = self.clamped();
        if c.nu < 2 || c.nv < 2 || c.poles.iter().any(|q| q.len() != 4) {
            return None;
        }
        // The poles' numbers gone on with: the coordinates, and a rational
        // surface's weight with them.
        type Pole = [f64; 4];
        let plus = |a: Pole, b: Pole, s: f64| -> Pole { std::array::from_fn(|k| a[k] + s * b[k]) };
        let (pu, pv) = (c.u_degree, c.v_degree);
        if c.u_knots.len() != c.nu + pu + 1 || c.v_knots.len() != c.nv + pv + 1 {
            return None;
        }
        let at = |i: usize, j: usize| -> Pole {
            let q = &c.poles[i * c.nv + j];
            [q[0], q[1], q[2], q[3]]
        };
        // The derivative across an end of a clamped range: the degree times
        // the end pole's difference from its neighbour over the knot span
        // of the derivative's end pole.
        let difference = |a: Pole, b: Pole, p: usize, span: f64| -> Pole {
            std::array::from_fn(|k| (a[k] - b[k]) * (p as f64 / span))
        };
        let (uk, vk) = (&c.u_knots, &c.v_knots);
        let (nu, nv) = (c.nu, c.nv);
        // Su at the start (side 0) and the end (side 1) of u, per column j.
        let su: [Vec<Pole>; 2] = [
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
        let sv: [Vec<Pole>; 2] = [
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
        // A weight falling across an end reaches half the end's there at
        // the latest; in a corner both ways' falls add up, so each way
        // stops where it has fallen by a quarter.
        let reach = |by: f64, falls: &mut dyn Iterator<Item = (f64, f64)>| {
            falls.fold(
                by,
                |by, (w, dw)| {
                    if dw < 0.0 { by.min(0.25 * w / -dw) } else { by }
                },
            )
        };
        let (by_u, by_v) = if c.rational {
            if c.poles.iter().any(|q| q[3].is_nan() || q[3] <= 0.0) {
                return None;
            }
            // (Before the start the step is negative.)
            let mut across_u = (0..nv)
                .flat_map(|j| [(at(0, j)[3], -su[0][j][3]), (at(nu - 1, j)[3], su[1][j][3])]);
            let by_u = reach(by_u, &mut across_u);
            let mut across_v = (0..nu)
                .flat_map(|i| [(at(i, 0)[3], -sv[0][i][3]), (at(i, nv - 1)[3], sv[1][i][3])]);
            (by_u, reach(by_v, &mut across_v))
        } else {
            (by_u, by_v)
        };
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
                    q = plus(q, su[s][j], du);
                }
                if let Some(s) = side_v {
                    q = plus(q, sv[s][i], dv);
                }
                poles.push(q.to_vec());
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
            rational: c.rational,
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

/// A surface node's data for its evaluation, read from its fields once
/// ([`Eval`]; mitcad#4516: the fields looked up by name on each of millions
/// of evaluations). The frames' third axes are `axis x x` (`normal x x`
/// for a plane), as the parameterisations above take them.
pub(crate) enum SurfaceData {
    Plane {
        origin: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
    },
    Cylinder {
        origin: [f64; 3],
        axis: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        radius: f64,
    },
    Cone {
        origin: [f64; 3],
        axis: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        radius: f64,
        tan: f64,
    },
    Sphere {
        centre: [f64; 3],
        axis: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        radius: f64,
    },
    Torus {
        centre: [f64; 3],
        axis: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        major: f64,
        minor: f64,
    },
    BSurface(Rc<NurbsSurface>),
    Swept {
        section: u32,
        sweep: [f64; 3],
    },
    Spun {
        profile: u32,
        base: [f64; 3],
        /// The unit axis.
        axis: [f64; 3],
    },
    Offset {
        basis: u32,
        /// The offset with the surface's sense.
        offset: f64,
    },
}

impl SurfaceData {
    /// The point and first and second derivatives at (u, v) of a B-surface
    /// as it is continued past its ranges
    /// ([`NurbsSurface::derivatives_continued`], within them
    /// [`NurbsSurface::derivatives`]) and of a plane, cylinder, cone, sphere
    /// or torus in closed form; None for other kinds
    /// ([`Eval::surface_derivatives`] on the data looked up once: a foot's
    /// search takes them at each of its steps, mitcad#4693).
    pub(crate) fn derivatives(&self, u: f64, v: f64) -> Option<SurfaceDerivatives> {
        match self {
            SurfaceData::BSurface(n) => n.derivatives_continued(u, v),
            data => data.analytic_derivatives(u, v),
        }
    }

    /// The point of a plane, cylinder, cone, sphere or torus at (u, v), in
    /// the arithmetic of [`Eval::surface_point`]; None for other kinds.
    fn analytic_point(&self, u: f64, v: f64) -> Option<[f64; 3]> {
        Some(match self {
            SurfaceData::Plane { origin, x, y } => add(*origin, add(scale(*x, u), scale(*y, v))),
            SurfaceData::Cylinder {
                origin,
                axis,
                x,
                y,
                radius,
            } => add(
                *origin,
                add(
                    scale(add(scale(*x, u.cos()), scale(*y, u.sin())), *radius),
                    scale(*axis, v),
                ),
            ),
            SurfaceData::Cone {
                origin,
                axis,
                x,
                y,
                radius,
                tan,
            } => {
                let rho = radius + v * tan;
                add(
                    add(*origin, scale(*axis, v)),
                    scale(add(scale(*x, u.cos()), scale(*y, u.sin())), rho),
                )
            }
            SurfaceData::Sphere {
                centre,
                axis,
                x,
                y,
                radius,
            } => add(
                *centre,
                add(
                    scale(
                        add(scale(*x, u.cos()), scale(*y, u.sin())),
                        radius * v.cos(),
                    ),
                    scale(*axis, radius * v.sin()),
                ),
            ),
            SurfaceData::Torus {
                centre,
                axis,
                x,
                y,
                major,
                minor,
            } => add(
                *centre,
                add(
                    scale(
                        add(scale(*x, u.cos()), scale(*y, u.sin())),
                        major + minor * v.cos(),
                    ),
                    scale(*axis, minor * v.sin()),
                ),
            ),
            _ => return None,
        })
    }

    /// The point and first and second derivatives of a plane, cylinder,
    /// cone, sphere or torus at (u, v) in closed form (its point
    /// [`SurfaceData::analytic_point`]'s to the last bit); None for other
    /// kinds. A foot on these surfaces took its derivatives by the
    /// differences of nine points and four more for its normal, an offset
    /// of one five points for each of its own, most of the reading time of
    /// parts of many blends after mitcad#4610 (mitcad#4693).
    fn analytic_derivatives(&self, u: f64, v: f64) -> Option<SurfaceDerivatives> {
        let s = self.analytic_point(u, v)?;
        // The radial direction about an axis at the angle u and its turn.
        let around = |x: [f64; 3], y: [f64; 3]| {
            let (sin, cos) = u.sin_cos();
            (
                add(scale(x, cos), scale(y, sin)),
                add(scale(x, -sin), scale(y, cos)),
            )
        };
        let zero = [0.0; 3];
        Some(match self {
            SurfaceData::Plane { x, y, .. } => SurfaceDerivatives {
                s,
                su: *x,
                sv: *y,
                suu: zero,
                suv: zero,
                svv: zero,
            },
            SurfaceData::Cylinder {
                axis, x, y, radius, ..
            } => {
                let (r, t) = around(*x, *y);
                SurfaceDerivatives {
                    s,
                    su: scale(t, *radius),
                    sv: *axis,
                    suu: scale(r, -radius),
                    suv: zero,
                    svv: zero,
                }
            }
            SurfaceData::Cone {
                axis,
                x,
                y,
                radius,
                tan,
                ..
            } => {
                let (r, t) = around(*x, *y);
                let rho = radius + v * tan;
                SurfaceDerivatives {
                    s,
                    su: scale(t, rho),
                    sv: add(*axis, scale(r, *tan)),
                    suu: scale(r, -rho),
                    suv: scale(t, *tan),
                    svv: zero,
                }
            }
            SurfaceData::Sphere {
                axis, x, y, radius, ..
            } => {
                let (r, t) = around(*x, *y);
                let (sin, cos) = v.sin_cos();
                SurfaceDerivatives {
                    s,
                    su: scale(t, radius * cos),
                    sv: add(scale(r, -radius * sin), scale(*axis, radius * cos)),
                    suu: scale(r, -radius * cos),
                    suv: scale(t, -radius * sin),
                    svv: add(scale(r, -radius * cos), scale(*axis, -radius * sin)),
                }
            }
            SurfaceData::Torus {
                axis,
                x,
                y,
                major,
                minor,
                ..
            } => {
                let (r, t) = around(*x, *y);
                let (sin, cos) = v.sin_cos();
                let rho = major + minor * cos;
                SurfaceDerivatives {
                    s,
                    su: scale(t, rho),
                    sv: add(scale(r, -minor * sin), scale(*axis, minor * cos)),
                    suu: scale(r, -rho),
                    suv: scale(t, -minor * sin),
                    svv: add(scale(r, -minor * cos), scale(*axis, -minor * sin)),
                }
            }
            _ => return None,
        })
    }
}

/// The natural unit normal of a surface offset by `offset` along its basis's
/// natural unit normal N, from the basis's point and first and second
/// derivatives: the offset's first derivatives are `Su + offset Nu` and
/// `Sv + offset Nv`, N's by the derivatives of `Su x Sv` (Weingarten). None
/// where the basis's normal or the offset's vanishes (a collapsed edge, a
/// pole, an offset as large as a radius of curvature). In place of the
/// differences of four of the offset's points, each the basis's point and
/// normal (mitcad#4693).
pub(crate) fn offset_normal(d: &SurfaceDerivatives, offset: f64) -> Option<[f64; 3]> {
    let n = cross(d.su, d.sv);
    let len = dot(n, n).sqrt();
    d.normal()?;
    let unit_n = scale(n, 1.0 / len);
    let turn = |dn: [f64; 3]| scale(sub(dn, scale(unit_n, dot(unit_n, dn))), 1.0 / len);
    let nu = turn(add(cross(d.suu, d.sv), cross(d.su, d.suv)));
    let nv = turn(add(cross(d.suv, d.sv), cross(d.su, d.svv)));
    SurfaceDerivatives {
        s: add(d.s, scale(unit_n, offset)),
        su: add(d.su, scale(nu, offset)),
        sv: add(d.sv, scale(nv, offset)),
        suu: [0.0; 3],
        suv: [0.0; 3],
        svv: [0.0; 3],
    }
    .normal()
}

/// A curve node's data for its evaluation, read from its fields once.
enum CurveData {
    Line {
        origin: [f64; 3],
        direction: [f64; 3],
    },
    /// A circle or an ellipse: `centre + a x cos t + b y sin t`.
    Conic {
        centre: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        a: f64,
        b: f64,
    },
    BCurve(Rc<Nurbs>),
    Trimmed {
        basis: u32,
    },
    Sp {
        uv: Rc<Nurbs>,
        surface: u32,
    },
}

/// The evaluation of a file's curves and surfaces, its NURBS data parsed
/// once and each node's fields read once (a surface evaluated many times:
/// feet of points, intersection curves, blends; [`crate::exact`]).
pub struct Eval<'a> {
    pub file: &'a XtFile,
    surfaces: RefCell<NodeMap<u32, Option<Rc<NurbsSurface>>>>,
    curves: RefCell<NodeMap<u32, Option<Rc<Nurbs>>>>,
    /// By surface node.
    surface_data: RefCell<NodeMap<u32, Option<Rc<SurfaceData>>>>,
    /// By curve node.
    curve_data: RefCell<NodeMap<u32, Option<Rc<CurveData>>>>,
}

impl<'a> Eval<'a> {
    pub fn new(file: &'a XtFile) -> Eval<'a> {
        Eval {
            file,
            surfaces: RefCell::default(),
            curves: RefCell::default(),
            surface_data: RefCell::default(),
            curve_data: RefCell::default(),
        }
    }

    /// A surface node's data (None for kinds it cannot evaluate, or data
    /// that is incomplete).
    pub(crate) fn surface_data(&self, surface: u32) -> Option<Rc<SurfaceData>> {
        if let Some(d) = self.surface_data.borrow().get(&surface) {
            return d.clone();
        }
        let d = self
            .file
            .node(surface)
            .and_then(|s| self.read_surface(s))
            .map(Rc::new);
        self.surface_data.borrow_mut().insert(surface, d.clone());
        d
    }

    fn read_surface(&self, s: NodeRef<'_>) -> Option<SurfaceData> {
        let around = |x: [f64; 3], axis: [f64; 3]| (x, cross(axis, x));
        Some(match s.node_type() {
            node::PLANE => {
                let n = s.vector("normal")?;
                let x = s.vector("x_axis")?;
                SurfaceData::Plane {
                    origin: s.vector("pvec")?,
                    x,
                    y: cross(n, x),
                }
            }
            node::CYLINDER => {
                let axis = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, axis);
                SurfaceData::Cylinder {
                    origin: s.vector("pvec")?,
                    axis,
                    x,
                    y,
                    radius: s.real("radius")?,
                }
            }
            node::CONE => {
                let axis = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, axis);
                SurfaceData::Cone {
                    origin: s.vector("pvec")?,
                    axis,
                    x,
                    y,
                    radius: s.real("radius")?,
                    tan: s.real("sin_half_angle")? / s.real("cos_half_angle")?,
                }
            }
            node::SPHERE => {
                let axis = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, axis);
                SurfaceData::Sphere {
                    centre: s.vector("centre")?,
                    axis,
                    x,
                    y,
                    radius: s.real("radius")?,
                }
            }
            node::TORUS => {
                let axis = s.vector("axis")?;
                let (x, y) = around(s.vector("x_axis")?, axis);
                SurfaceData::Torus {
                    centre: s.vector("centre")?,
                    axis,
                    x,
                    y,
                    major: s.real("major_radius")?,
                    minor: s.real("minor_radius")?,
                }
            }
            node::B_SURFACE => SurfaceData::BSurface(self.nurbs_surface(s.to("nurbs")?)?),
            node::SWEPT_SURF => SurfaceData::Swept {
                section: s.ptr("section")?,
                sweep: s.vector("sweep")?,
            },
            node::SPUN_SURF => SurfaceData::Spun {
                profile: s.ptr("profile")?,
                base: s.vector("base")?,
                axis: unit(s.vector("axis")?),
            },
            node::OFFSET_SURF => {
                let sense = if s.char("sense") == Some('-') {
                    -1.0
                } else {
                    1.0
                };
                SurfaceData::Offset {
                    basis: s.ptr("surface")?,
                    offset: s.real("offset")? * sense,
                }
            }
            _ => return None,
        })
    }

    /// A curve node's data (None for kinds it cannot evaluate, or data that
    /// is incomplete).
    fn curve_data(&self, curve: u32) -> Option<Rc<CurveData>> {
        if let Some(d) = self.curve_data.borrow().get(&curve) {
            return d.clone();
        }
        let d = self
            .file
            .node(curve)
            .and_then(|c| self.read_curve(c))
            .map(Rc::new);
        self.curve_data.borrow_mut().insert(curve, d.clone());
        d
    }

    fn read_curve(&self, c: NodeRef<'_>) -> Option<CurveData> {
        Some(match c.node_type() {
            node::LINE => CurveData::Line {
                origin: c.vector("pvec")?,
                direction: c.vector("direction")?,
            },
            node::CIRCLE | node::ELLIPSE => {
                let (a, b) = if c.node_type() == node::CIRCLE {
                    let r = c.real("radius")?;
                    (r, r)
                } else {
                    (c.real("major_radius")?, c.real("minor_radius")?)
                };
                let n = c.vector("normal")?;
                let x = c.vector("x_axis")?;
                CurveData::Conic {
                    centre: c.vector("centre")?,
                    x,
                    y: cross(n, x),
                    a,
                    b,
                }
            }
            node::B_CURVE => CurveData::BCurve(self.nurbs_curve(c.to("nurbs")?)?),
            node::TRIMMED_CURVE => CurveData::Trimmed {
                basis: c.ptr("basis_curve")?,
            },
            node::SP_CURVE => CurveData::Sp {
                uv: self.nurbs_curve(c.to("b_curve")?.to("nurbs")?)?,
                surface: c.ptr("surface")?,
            },
            _ => return None,
        })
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

    /// The point and first and second derivatives of a B-surface node at
    /// (u, v), within its ranges and past them as it is continued
    /// ([`NurbsSurface::derivatives_continued`]), of a plane, cylinder,
    /// cone, sphere or torus in closed form (mitcad#4693); None for other
    /// kinds (the differences of the points then).
    pub(crate) fn surface_derivatives(
        &self,
        surface: u32,
        u: f64,
        v: f64,
    ) -> Option<SurfaceDerivatives> {
        self.surface_data(surface)?.derivatives(u, v)
    }

    /// The natural unit normal (du x dv) of a surface node: a B-surface's
    /// within its ranges and an analytic surface's from its derivatives, an
    /// offset's of either from its basis's ([`offset_normal`]), else by
    /// differences.
    pub fn surface_normal(&self, surface: u32, u: f64, v: f64) -> Option<[f64; 3]> {
        self.surface_normal_depth(surface, u, v, 0)
    }

    fn curve_point_depth(&self, curve: u32, t: f64, depth: usize) -> Option<[f64; 3]> {
        if depth > 8 {
            return None;
        }
        let data = self.curve_data(curve)?;
        match &*data {
            CurveData::Line { origin, direction } => Some(add(*origin, scale(*direction, t))),
            CurveData::Conic { centre, x, y, a, b } => Some(add(
                *centre,
                add(scale(*x, a * t.cos()), scale(*y, b * t.sin())),
            )),
            CurveData::BCurve(n) => n.point(t),
            CurveData::Trimmed { basis } => self.curve_point_depth(*basis, t, depth + 1),
            CurveData::Sp { uv, surface } => {
                let [u, v] = uv.point_2d(t)?;
                self.surface_point_depth(*surface, u, v, depth + 1)
            }
        }
    }

    /// The point of a swept surface's section at `t`: a B-curve continued
    /// past its range along its end's tangent ([`Nurbs::eval_continued`]),
    /// any other curve as it is.
    fn section_point(&self, curve: u32, t: f64, depth: usize) -> Option<[f64; 3]> {
        if let CurveData::BCurve(n) = &*self.curve_data(curve)? {
            return n.point_continued(t);
        }
        self.curve_point_depth(curve, t, depth)
    }

    fn surface_point_depth(&self, surface: u32, u: f64, v: f64, depth: usize) -> Option<[f64; 3]> {
        if depth > 8 {
            return None;
        }
        let data = self.surface_data(surface)?;
        if let Some(p) = data.analytic_point(u, v) {
            return Some(p);
        }
        Some(match &*data {
            SurfaceData::Plane { .. }
            | SurfaceData::Cylinder { .. }
            | SurfaceData::Cone { .. }
            | SurfaceData::Sphere { .. }
            | SurfaceData::Torus { .. } => return None,
            SurfaceData::BSurface(n) => n.eval_continued(u, v),
            SurfaceData::Swept { section, sweep } => {
                let c = self.section_point(*section, u, depth + 1)?;
                add(c, scale(*sweep, v))
            }
            SurfaceData::Spun {
                profile,
                base,
                axis,
            } => {
                let c = self.curve_point_depth(*profile, u, depth + 1)?;
                let (base, a) = (*base, *axis);
                let z = add(base, scale(a, dot(sub(c, base), a)));
                let r = sub(c, z);
                add(z, add(scale(r, v.cos()), scale(cross(a, r), v.sin())))
            }
            SurfaceData::Offset { basis, offset } => {
                // A B-surface or analytic basis's point and normal from one
                // evaluation of its derivatives (mitcad#4610, mitcad#4693:
                // five points each).
                if let Some(d) = self.surface_derivatives(*basis, u, v)
                    && let Some(n) = d.normal()
                {
                    return Some(add(d.s, scale(n, *offset)));
                }
                let p = self.surface_point_depth(*basis, u, v, depth + 1)?;
                let n = self.surface_normal_depth(*basis, u, v, depth + 1)?;
                add(p, scale(n, *offset))
            }
        })
    }

    fn surface_normal_depth(&self, surface: u32, u: f64, v: f64, depth: usize) -> Option<[f64; 3]> {
        if let Some(n) = self
            .surface_derivatives(surface, u, v)
            .and_then(|d| d.normal())
        {
            return Some(n);
        }
        if let SurfaceData::Offset { basis, offset } = &*self.surface_data(surface)?
            && let Some(n) = self
                .surface_derivatives(*basis, u, v)
                .and_then(|d| offset_normal(&d, *offset))
        {
            return Some(n);
        }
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

    /// A rational surface goes on along its tangent lines too (mitcad#2930):
    /// a quarter cylinder of radius 1 about z, 2 high.
    #[test]
    fn a_rational_surface_continues_along_its_tangents() {
        let h = 0.5f64.sqrt();
        let arc = [[1.0, 0.0, 1.0], [1.0, 1.0, h], [0.0, 1.0, 1.0]];
        let s = NurbsSurface {
            u_degree: 2,
            v_degree: 1,
            u_knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            v_knots: vec![0.0, 0.0, 1.0, 1.0],
            nu: 3,
            nv: 2,
            poles: arc
                .iter()
                .flat_map(|q| [0.0, 2.0].map(|z| vec![q[0] * q[2], q[1] * q[2], z * q[2], q[2]]))
                .collect(),
            rational: true,
            u_periodic: false,
            v_periodic: false,
            u_closed: false,
            v_closed: false,
        };
        let c = s.continued(0.5, 0.5).unwrap();
        assert!(c.rational);
        assert!(c.poles.iter().all(|q| q[3] >= 0.5), "{:?}", c.poles);
        let ((u0, u1), (v0, v1)) = (c.u_range(), c.v_range());
        assert!(u0 < -0.1 && u1 > 1.1, "{u0} {u1}");
        assert_eq!((v0, v1), (-0.5, 1.5));
        // Within its ranges the surface itself.
        for (u, v) in [(0.0, 0.0), (0.3, 0.6), (1.0, 1.0)] {
            assert!(close(&c.eval(u, v), &s.eval(u, v)), "at {u} {v}");
        }
        // No weight falls across an end, so the whole half is gone on by.
        assert_eq!((u0, u1), (-0.5, 1.5));
        // The weight half a range past either end of the arc is 2 - h (its
        // derivative there 2 (1 - h) outwards), so a step from the end is
        // 1 / (2 - h) of the file's: the tangents 2h (0, 1) and 2h (-1, 0).
        let k = 1.0 / (2.0 - h);
        for (v, end) in [(-0.4, 0.0), (0.5, 0.5), (1.4, 1.0)] {
            // Before the arc's start (1, 0) down the line x = 1, past its
            // end (0, 1) along y = 1; in the corners (v past its range too)
            // in the tangent plane there, both steps shortened alike.
            let z = 2.0 * end + 2.0 * (v - end) * k;
            let (p, q) = (c.eval(u0, v), c.eval(u1, v));
            assert!(close(&p, &[1.0, -h * k, z]), "at {v}: {p:?}");
            assert!(close(&q, &[-h * k, 1.0, z]), "at {v}: {q:?}");
            // Past v's range alone: straight up the cylinder.
            let r = c.eval(0.3, v);
            let foot = s.eval(0.3, 0.0);
            assert!(close(&r, &[foot[0], foot[1], 2.0 * v]), "at {v}: {r:?}");
        }
        // A weight that is no weight: not continued.
        let mut bad = s.clone();
        bad.poles[0][3] = 0.0;
        assert!(bad.continued(0.5, 0.5).is_none());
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

    /// The knot span by bisection is the scan's from the degree up
    /// (mitcad#4516): at and between knots, repeated knots, before the
    /// first and past the last, and NaN.
    #[test]
    fn the_knot_span_is_the_scans() {
        let scan = |knots: &[f64], p: usize, n: usize, t: f64| {
            let mut k = p;
            while k < n - 1 && knots[k + 1] <= t {
                k += 1;
            }
            k
        };
        let knots = [0.0, 0.0, 0.0, 0.3, 0.3, 0.45, 0.7, 1.0, 1.0, 1.0];
        let (p, n) = (2, 7);
        let mut ts = vec![-1.0, 2.0, f64::NAN, 0.0, 0.3, 0.45, 0.7, 1.0];
        ts.extend((0..=40).map(|i| -0.1 + f64::from(i) * 0.03));
        for t in ts {
            assert_eq!(span_of(&knots, p, n, t), scan(&knots, p, n, t), "at {t}");
        }
        // Degree 1 of two poles, and one pole of degree 0.
        let line = [0.0, 0.0, 1.0, 1.0];
        for t in [-1.0, 0.0, 0.5, 1.0, 3.0] {
            assert_eq!(span_of(&line, 1, 2, t), scan(&line, 1, 2, t));
            assert_eq!(span_of(&line, 0, 1, t), scan(&line, 0, 1, t));
        }
    }

    /// The basis functions' derivatives sum to the partition of unity's (1,
    /// 0, 0), and a surface's derivatives (mitcad#4610) are its points'
    /// differences: a rational surface of several spans each way, at its
    /// knots and its ranges' ends too; its point is the evaluation's within
    /// rounding; past a range there are none.
    #[test]
    fn a_surfaces_derivatives_are_its_points_differences() {
        let knots = [0.0, 0.0, 0.0, 0.0, 0.25, 0.6, 0.6, 1.0, 1.0, 1.0, 1.0];
        for i in 0..=20 {
            let t = f64::from(i) / 20.0;
            let k = span_of(&knots, 3, 7, t);
            let mut ders = [[0.0; SMALL_ORDER]; 3];
            basis_derivatives(3, &knots, k, t, &mut ders).unwrap();
            let sums = ders.map(|row| row.iter().sum::<f64>());
            assert!((sums[0] - 1.0).abs() < 1e-12, "at {t}: {sums:?}");
            assert!(
                sums[1].abs() < 1e-9 && sums[2].abs() < 1e-7,
                "at {t}: {sums:?}"
            );
        }
        let poles: Vec<Vec<f64>> = (0..6)
            .flat_map(|i| {
                (0..5).map(move |j| {
                    let w = 1.0 + 0.1 * f64::from(i * 5 + j % 3);
                    let (x, y) = (f64::from(i), f64::from(j));
                    vec![x * w, y * w, (x * y).sin() * w, w]
                })
            })
            .collect();
        let s = NurbsSurface {
            u_degree: 2,
            v_degree: 3,
            u_knots: vec![0.0, 0.0, 0.0, 0.3, 0.45, 0.8, 1.0, 1.0, 1.0],
            v_knots: vec![0.0, 0.0, 0.0, 0.0, 0.7, 2.0, 2.0, 2.0, 2.0],
            nu: 6,
            nv: 5,
            poles,
            rational: true,
            u_periodic: false,
            v_periodic: false,
            u_closed: false,
            v_closed: false,
        };
        let near = |a: [f64; 3], b: [f64; 3], tol: f64| {
            let d = sub(a, b);
            dot(d, d).sqrt() <= tol * (1.0 + dot(b, b).sqrt())
        };
        // Within a span: central differences (u, v at least h from a knot).
        let h = 1e-5;
        for (u, v) in [
            (0.1, 0.2),
            (0.37, 1.1),
            (0.6, 0.5),
            (0.9, 1.7),
            (0.31, 0.71),
        ] {
            let d = s.derivatives(u, v).unwrap();
            assert!(near(d.s, s.eval(u, v), 1e-13), "point at {u} {v}");
            let e = |du: f64, dv: f64| s.eval(u + du, v + dv);
            let su = scale(sub(e(h, 0.0), e(-h, 0.0)), 0.5 / h);
            let sv = scale(sub(e(0.0, h), e(0.0, -h)), 0.5 / h);
            let suu = scale(
                add(sub(e(h, 0.0), scale(d.s, 2.0)), e(-h, 0.0)),
                1.0 / (h * h),
            );
            let svv = scale(
                add(sub(e(0.0, h), scale(d.s, 2.0)), e(0.0, -h)),
                1.0 / (h * h),
            );
            let suv = scale(
                sub(sub(e(h, h), e(h, -h)), sub(e(-h, h), e(-h, -h))),
                0.25 / (h * h),
            );
            assert!(near(d.su, su, 1e-7), "su at {u} {v}: {:?} {su:?}", d.su);
            assert!(near(d.sv, sv, 1e-7), "sv at {u} {v}: {:?} {sv:?}", d.sv);
            assert!(
                near(d.suu, suu, 1e-3),
                "suu at {u} {v}: {:?} {suu:?}",
                d.suu
            );
            assert!(
                near(d.suv, suv, 1e-3),
                "suv at {u} {v}: {:?} {suv:?}",
                d.suv
            );
            assert!(
                near(d.svv, svv, 1e-3),
                "svv at {u} {v}: {:?} {svv:?}",
                d.svv
            );
            let n = d.normal().unwrap();
            assert!(near(n, unit(cross(su, sv)), 1e-7), "normal at {u} {v}");
        }
        // At a knot and at the ranges' ends: the one-sided difference from
        // inside the span the derivatives are taken in (first derivatives
        // are continuous across these knots).
        for (u, v) in [(0.3, 0.7), (0.0, 0.0), (1.0, 2.0), (0.45, 2.0)] {
            let d = s.derivatives(u, v).unwrap();
            assert!(near(d.s, s.eval(u, v), 1e-13), "point at {u} {v}");
            let du = if u < 1.0 { h } else { -h };
            let su = scale(sub(s.eval(u + du, v), d.s), 1.0 / du);
            assert!(near(d.su, su, 1e-3), "su at {u} {v}: {:?} {su:?}", d.su);
        }
        assert!(s.derivatives(-0.01, 0.5).is_none());
        assert!(s.derivatives(0.5, 2.01).is_none());
        // Past the ranges, the continuation's own (mitcad#4693): within
        // them `derivatives` to the last bit; in the strips along each end
        // and in the corners the first derivatives the central differences
        // of `eval_continued` (its points within rounding), the second ones
        // those of the first. The continuation's points carry the noise of
        // its one-sided difference across the end (a step of a millionth of
        // the range: a few nanometres per unit past the end), so the
        // differences here take a step of 1e-4 and a tolerance of 1e-4 (at
        // 1e-5 that noise alone was 5e-6 of a first derivative); a wrong
        // derivative is off by its own size.
        for (u, v) in [(0.37, 1.1), (0.0, 0.0)] {
            let (a, b) = (
                s.derivatives(u, v).unwrap(),
                s.derivatives_continued(u, v).unwrap(),
            );
            assert_eq!(
                (a.s, a.su, a.sv, a.suu, a.suv, a.svv),
                (b.s, b.su, b.sv, b.suu, b.suv, b.svv)
            );
        }
        for (u, v) in [
            (-0.2, 0.9),
            (1.3, 1.1),
            (0.5, -0.4),
            (0.6, 2.5),
            (-0.1, 2.3),
            (1.2, -0.2),
        ] {
            let d = s.derivatives_continued(u, v).unwrap();
            assert!(near(d.s, s.eval_continued(u, v), 1e-8), "point at {u} {v}");
            let hc = 1e-4;
            let e = |du: f64, dv: f64| s.eval_continued(u + du, v + dv);
            let su = scale(sub(e(hc, 0.0), e(-hc, 0.0)), 0.5 / hc);
            let sv = scale(sub(e(0.0, hc), e(0.0, -hc)), 0.5 / hc);
            let f = |du: f64, dv: f64| s.derivatives_continued(u + du, v + dv).unwrap();
            let suu = scale(sub(f(hc, 0.0).su, f(-hc, 0.0).su), 0.5 / hc);
            let suv = scale(sub(f(0.0, hc).su, f(0.0, -hc).su), 0.5 / hc);
            let svu = scale(sub(f(hc, 0.0).sv, f(-hc, 0.0).sv), 0.5 / hc);
            let svv = scale(sub(f(0.0, hc).sv, f(0.0, -hc).sv), 0.5 / hc);
            assert!(near(d.su, su, 1e-4), "su at {u} {v}: {:?} {su:?}", d.su);
            assert!(near(d.sv, sv, 1e-4), "sv at {u} {v}: {:?} {sv:?}", d.sv);
            assert!(
                near(d.suv, svu, 1e-3),
                "suv (along u) at {u} {v}: {:?} {svu:?}",
                d.suv
            );
            assert!(
                near(d.suu, suu, 1e-3),
                "suu at {u} {v}: {:?} {suu:?}",
                d.suu
            );
            assert!(
                near(d.suv, suv, 1e-3),
                "suv at {u} {v}: {:?} {suv:?}",
                d.suv
            );
            assert!(
                near(d.svv, svv, 1e-3),
                "svv at {u} {v}: {:?} {svv:?}",
                d.svv
            );
            // Linear across the end it lies past.
            if !(0.0..=1.0).contains(&u) {
                assert_eq!(d.suu, [0.0; 3]);
            }
            if !(0.0..=2.0).contains(&v) {
                assert_eq!(d.svv, [0.0; 3]);
            }
        }
    }

    /// The evaluation on the stack gives the allocating evaluation's values
    /// to the last bit (mitcad#4516): a rational surface of several spans
    /// each way, a curve in 3D and one in 2D, and a curve continued past
    /// its ends.
    #[test]
    fn the_evaluation_on_the_stack_is_the_allocating_ones() {
        let poles: Vec<Vec<f64>> = (0..6)
            .flat_map(|i| {
                (0..5).map(move |j| {
                    let w = 1.0 + 0.1 * f64::from(i * 5 + j % 3);
                    let (x, y) = (f64::from(i), f64::from(j));
                    vec![x * w, y * w, (x * y).sin() * w, w]
                })
            })
            .collect();
        let s = NurbsSurface {
            u_degree: 2,
            v_degree: 3,
            u_knots: vec![0.0, 0.0, 0.0, 0.3, 0.45, 0.8, 1.0, 1.0, 1.0],
            v_knots: vec![0.0, 0.0, 0.0, 0.0, 0.7, 2.0, 2.0, 2.0, 2.0],
            nu: 6,
            nv: 5,
            poles,
            rational: true,
            u_periodic: false,
            v_periodic: false,
            u_closed: false,
            v_closed: false,
        };
        // The allocating evaluation: the span's rows by `de_boor`.
        let allocating = |u: f64, v: f64| {
            let (u, v) = (u.clamp(0.0, 1.0), v.clamp(0.0, 2.0));
            let p = 2;
            let k = span_of(&s.u_knots, p, s.nu, u);
            let col: Vec<Vec<f64>> = (k - p..=k)
                .map(|iu| de_boor(3, &s.v_knots, &s.poles[iu * 5..(iu + 1) * 5], v))
                .collect();
            let h = de_boor(p, &s.u_knots[k - p..=k + p], &col, u);
            [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
        };
        for i in -2..=22 {
            for j in -2..=22 {
                let (u, v) = (f64::from(i) / 20.0, f64::from(j) / 10.0);
                let (a, b) = (s.eval(u, v), allocating(u, v));
                assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits), "at {u} {v}");
            }
        }
        let curve = |width: usize| Nurbs {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 0.25, 0.6, 1.0, 1.0, 1.0, 1.0],
            poles: (0..6)
                .map(|i| {
                    let w = 1.0 + 0.2 * f64::from(i % 2);
                    let x = f64::from(i);
                    let mut q = vec![x * w, (x * 0.7).cos() * w, x * x * 0.1 * w, w];
                    q.drain(width - 1..3);
                    q
                })
                .collect(),
            rational: true,
            periodic: false,
            closed: false,
        };
        let (c3, c2) = (curve(4), curve(3));
        let bits = |p: &[f64]| p.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        for i in -10..=30 {
            let t = f64::from(i) / 20.0;
            assert_eq!(bits(&c3.point(t).unwrap()), bits(&c3.eval(t)), "at {t}");
            assert_eq!(bits(&c2.point_2d(t).unwrap()), bits(&c2.eval(t)), "at {t}");
            assert_eq!(
                bits(&c3.point_continued(t).unwrap()),
                bits(&c3.eval_continued(t)),
                "at {t}"
            );
        }
        assert!(c2.point(0.5).is_none());
        // A degree past the small triangles' (9: the larger ones).
        let high = Nurbs {
            degree: 9,
            knots: [vec![0.0; 10], vec![1.0; 10]].concat(),
            poles: (0..10)
                .map(|i| {
                    let x = f64::from(i);
                    vec![x, x.sin(), 0.1 * x * x, 1.0]
                })
                .collect(),
            rational: false,
            periodic: false,
            closed: false,
        };
        for i in 0..=10 {
            let t = f64::from(i) / 10.0;
            assert_eq!(bits(&high.point(t).unwrap()), bits(&high.eval(t)), "at {t}");
        }
    }

    /// The analytic surfaces of a tilted frame, for the closed-form
    /// derivatives' tests (mitcad#4693).
    fn analytic_surfaces() -> Vec<SurfaceData> {
        let axis = unit([0.2, -0.3, 1.0]);
        let x = unit(cross([0.0, 1.0, 0.0], axis));
        let y = cross(axis, x);
        let origin = [0.01, -0.02, 0.005];
        vec![
            SurfaceData::Plane { origin, x, y },
            SurfaceData::Cylinder {
                origin,
                axis,
                x,
                y,
                radius: 0.004,
            },
            SurfaceData::Cone {
                origin,
                axis,
                x,
                y,
                radius: 0.004,
                tan: 0.6,
            },
            SurfaceData::Sphere {
                centre: origin,
                axis,
                x,
                y,
                radius: 0.006,
            },
            SurfaceData::Torus {
                centre: origin,
                axis,
                x,
                y,
                major: 0.01,
                minor: 0.002,
            },
        ]
    }

    /// The closed-form derivatives of a plane, cylinder, cone, sphere and
    /// torus (mitcad#4693) are their points' differences, their point the
    /// evaluation's to the last bit, and their normal the differences'.
    #[test]
    fn an_analytic_surfaces_derivatives_are_its_points_differences() {
        let near = |a: [f64; 3], b: [f64; 3], tol: f64| {
            let d = sub(a, b);
            dot(d, d).sqrt() <= tol
        };
        let h = 1e-5;
        for (i, s) in analytic_surfaces().iter().enumerate() {
            for (u, v) in [
                (0.0, 0.0),
                (0.7, 0.003),
                (2.5, -0.4),
                (-1.2, 1.1),
                (4.0, 0.01),
            ] {
                let d = s.analytic_derivatives(u, v).unwrap();
                let e = |du: f64, dv: f64| s.analytic_point(u + du, v + dv).unwrap();
                assert_eq!(d.s.map(f64::to_bits), e(0.0, 0.0).map(f64::to_bits));
                let su = scale(sub(e(h, 0.0), e(-h, 0.0)), 0.5 / h);
                let sv = scale(sub(e(0.0, h), e(0.0, -h)), 0.5 / h);
                let suu = scale(
                    add(sub(e(h, 0.0), scale(d.s, 2.0)), e(-h, 0.0)),
                    1.0 / (h * h),
                );
                let svv = scale(
                    add(sub(e(0.0, h), scale(d.s, 2.0)), e(0.0, -h)),
                    1.0 / (h * h),
                );
                let suv = scale(
                    sub(sub(e(h, h), e(h, -h)), sub(e(-h, h), e(-h, -h))),
                    0.25 / (h * h),
                );
                let at = format!("surface {i} at {u} {v}");
                assert!(near(d.su, su, 1e-9), "su of {at}: {:?} {su:?}", d.su);
                assert!(near(d.sv, sv, 1e-9), "sv of {at}: {:?} {sv:?}", d.sv);
                assert!(near(d.suu, suu, 1e-4), "suu of {at}: {:?} {suu:?}", d.suu);
                assert!(near(d.suv, suv, 1e-4), "suv of {at}: {:?} {suv:?}", d.suv);
                assert!(near(d.svv, svv, 1e-4), "svv of {at}: {:?} {svv:?}", d.svv);
                let n = d.normal().unwrap();
                assert!(near(n, unit(cross(su, sv)), 1e-6), "normal of {at}");
            }
        }
        // Other kinds have none (their points' differences, or a B-surface's
        // own derivatives).
        assert!(
            SurfaceData::Offset {
                basis: 1,
                offset: 0.001
            }
            .analytic_derivatives(0.0, 0.0)
            .is_none()
        );
    }

    /// An offset's normal from its basis's derivatives (mitcad#4693) is the
    /// differences' of the offset's points: outwards, inwards, and inwards
    /// past the radius of curvature, where the offset turns over and its
    /// natural normal with it.
    #[test]
    fn an_offsets_normal_is_its_points_differences() {
        let h = 1e-6;
        let surfaces = analytic_surfaces();
        for (i, s) in surfaces.iter().enumerate() {
            for offset in [0.001, -0.001, -0.003] {
                for (u, v) in [(0.7, 0.003), (2.5, -0.4), (-1.2, 1.1)] {
                    let point = |u: f64, v: f64| {
                        let d = s.analytic_derivatives(u, v).unwrap();
                        add(d.s, scale(d.normal().unwrap(), offset))
                    };
                    let du = sub(point(u + h, v), point(u - h, v));
                    let dv = sub(point(u, v + h), point(u, v - h));
                    let expected = unit(cross(du, dv));
                    let d = s.analytic_derivatives(u, v).unwrap();
                    let n = offset_normal(&d, offset).unwrap();
                    let e = sub(n, expected);
                    assert!(
                        dot(e, e).sqrt() < 1e-6,
                        "surface {i} offset {offset} at {u} {v}: {n:?} {expected:?}"
                    );
                }
            }
        }
    }
}
