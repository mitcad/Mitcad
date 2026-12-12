// SPDX-License-Identifier: MIT
//! Newton / Levenberg-Marquardt iteration on the residual equations of one
//! component, the drag iteration, and the solve driver of [`System`].
//!
//! The step is the minimum-norm (in the weighted metric `W = D^-1`)
//! Levenberg-Marquardt step in its dual form
//! `dx = -D J^T (J D J^T + mu I)^-1 f`, which equals
//! `-(J^T J + mu W)^-1 J^T f`. For under-constrained sketches (the usual
//! case) it moves the geometry as little as possible; with `mu -> 0` it is
//! the Gauss-Newton step of minimal norm. `mu` follows the gain ratio
//! (Nielsen's update), so far-off starting geometry still converges.
//!
//! The iterations work on any residual equations ([`Equations`]): the
//! sketch's and the rigid bodies' of `rigid.rs`.

use crate::analysis;
use crate::direction;
use crate::prepare::{Component, Prepared, prepare};
use crate::scalar::{Dual, LANES};
use crate::sparse::{Factor, Rows};
use crate::system::{EntityData, ParamKind, System};
use crate::types::*;

/// Residual equations of components of unknowns, as the iterations and
/// the rank analysis see them.
pub(crate) trait Equations {
    /// The residuals of `comp`'s rows at `params` (global unknowns) and,
    /// with `jac`, the Jacobian in `comp.jac`'s pattern.
    fn evaluate(
        &self,
        comp: &Component,
        params: &[f64],
        scale: f64,
        f: &mut [f64],
        jac: Option<&mut Rows>,
    );

    /// The range a global unknown is kept in, if it has one.
    fn bounds(&self, var: usize) -> Option<(f64, f64)>;
}

/// The sketch's equations.
pub(crate) struct SketchEquations<'a> {
    pub prep: &'a Prepared,
    pub pkind: &'a [ParamKind],
}

impl Equations for SketchEquations<'_> {
    fn evaluate(
        &self,
        comp: &Component,
        params: &[f64],
        scale: f64,
        f: &mut [f64],
        jac: Option<&mut Rows>,
    ) {
        evaluate(self.prep, comp, params, scale, f, jac);
    }

    fn bounds(&self, var: usize) -> Option<(f64, f64)> {
        match self.pkind[var] {
            ParamKind::SplineT { lo, hi } => Some((lo, hi)),
            _ => None,
        }
    }
}

/// Residuals (and optionally the Jacobian) of a component.
pub(crate) fn evaluate(
    prep: &Prepared,
    comp: &Component,
    params: &[f64],
    scale: f64,
    f: &mut [f64],
    jac: Option<&mut Rows>,
) {
    match jac {
        None => {
            let mut x = Vec::new();
            for (r, &ei) in comp.eqs.iter().enumerate() {
                let eq = &prep.eqs[ei];
                x.clear();
                x.extend(eq.vars.iter().map(|&g| params[g]));
                f[r] = eq.kind.residual(&x, eq.value, scale);
            }
        }
        Some(jac) => {
            let mut x: Vec<Dual> = Vec::new();
            for (r, &ei) in comp.eqs.iter().enumerate() {
                let eq = &prep.eqs[ei];
                let n = eq.vars.len();
                let base = jac.ptr[r];
                let mut start = 0;
                loop {
                    x.clear();
                    x.extend(eq.vars.iter().enumerate().map(|(i, &g)| {
                        let lane = (i >= start && i < start + LANES).then(|| i - start);
                        Dual::var(params[g], lane)
                    }));
                    let v = eq.kind.residual(&x, eq.value, scale);
                    f[r] = v.v;
                    for i in start..(start + LANES).min(n) {
                        jac.val[base + i] = v.d[i - start];
                    }
                    start += LANES;
                    if start >= n {
                        break;
                    }
                }
            }
        }
    }
}

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0, |m, x| m.max(x.abs()))
}

fn norm2(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum()
}

/// Keeps bounded unknowns (curve parameters, limited motions) in range.
fn clamp(eqs: &dyn Equations, params: &mut [f64], vars: &[usize]) {
    for &g in vars {
        if let Some((lo, hi)) = eqs.bounds(g) {
            params[g] = params[g].clamp(lo, hi);
        }
    }
}

/// The most times a continuation step is halved because an arc came out
/// on the other side of its chord (mitcad#1774).
const MAX_SPLITS: usize = 8;

/// How far from a half circle (the sine of its sweep) an arc's side counts:
/// an arc nearer a half circle may pass it as the geometry changes.
const SIDE_MARGIN: f64 = 0.1;

/// Whether an arc of `before` lies clearly on the other side of its chord
/// in `now` ([`System::arc_sides`]).
fn flipped(before: &[(usize, f64)], now: &[(usize, f64)]) -> bool {
    // The same arcs in the same order: those of one system.
    before.iter().zip(now).any(|(&(i, b), &(j, n))| {
        i == j && b.abs() > SIDE_MARGIN && n.abs() > SIDE_MARGIN && b.signum() != n.signum()
    })
}

pub(crate) struct Run {
    pub converged: bool,
    pub iterations: usize,
    pub residual: f64,
}

/// Workspace for one component.
pub(crate) struct Work {
    pub f: Vec<f64>,
    fnew: Vec<f64>,
    pub jac: Rows,
    factor: Factor,
    lam: Vec<f64>,
    dx: Vec<f64>,
    w: Vec<f64>,
    saved: Vec<f64>,
}

impl Work {
    pub fn new(comp: &Component) -> Work {
        let m = comp.eqs.len();
        Work {
            f: vec![0.0; m],
            fnew: vec![0.0; m],
            jac: comp.jac.clone(),
            factor: Factor::new(&comp.plan.sym),
            lam: vec![0.0; m],
            dx: vec![0.0; comp.vars.len()],
            w: Vec::new(),
            saved: vec![0.0; comp.vars.len()],
        }
    }

    /// `dx = g - D J^T (J D J^T + mu I)^-1 (J g + f)` with the factor of the
    /// current Jacobian (`g = 0` for a plain Newton/LM step).
    fn step(&mut self, comp: &Component, dcol: &[f64], g: Option<&[f64]>) {
        let sym = &comp.plan.sym;
        let m = comp.eqs.len();
        for i in 0..m {
            let mut rhs = self.f[i];
            if let Some(g) = g {
                let (cols, vals) = self.jac.row(i);
                rhs += cols.iter().zip(vals).map(|(&c, &v)| v * g[c]).sum::<f64>();
            }
            self.lam[sym.pos[i]] = rhs;
        }
        self.factor.solve(sym, &mut self.lam);
        match g {
            Some(g) => self.dx.copy_from_slice(g),
            None => self.dx.iter_mut().for_each(|x| *x = 0.0),
        }
        for i in 0..m {
            let l = self.lam[sym.pos[i]];
            if l != 0.0 {
                let (cols, vals) = self.jac.row(i);
                for (&c, &v) in cols.iter().zip(vals) {
                    self.dx[c] -= dcol[c] * v * l;
                }
            }
        }
    }

    fn jac_times(&self, i: usize, dx: &[f64]) -> f64 {
        let (cols, vals) = self.jac.row(i);
        cols.iter().zip(vals).map(|(&c, &v)| v * dx[c]).sum()
    }
}

pub(crate) struct Ctx<'a> {
    pub eqs: &'a dyn Equations,
    pub scale: f64,
    pub tol: f64,
    pub max_iterations: usize,
}

/// Levenberg-Marquardt on one component until every residual is below the
/// tolerance.
pub(crate) fn lm(ctx: &Ctx, comp: &Component, params: &mut [f64], work: &mut Work) -> Run {
    lm_damped(ctx, comp, params, work, 1e-10)
}

/// [`lm`] whose first step is damped by `damping` times the largest
/// diagonal entry of the normal matrix ([`lm`]'s is 1e-10: nearly a
/// Gauss-Newton step). A damping near 1 moves each step at most about as
/// far as the residuals are, also along directions the rows leave nearly
/// free, and the damping then falls as steps succeed (mitcad#4389).
pub(crate) fn lm_damped(
    ctx: &Ctx,
    comp: &Component,
    params: &mut [f64],
    work: &mut Work,
    damping: f64,
) -> Run {
    let sym = &comp.plan.sym;
    ctx.eqs.evaluate(comp, params, ctx.scale, &mut work.f, None);
    let mut fn2 = norm2(&work.f);
    let mut mu = -1.0;
    let mut nu = 2.0;
    let mut max_diag: f64 = 0.0;
    let mut need_jac = true;
    let mut slow = 0;
    // Iterate a little past the tolerance (Newton converges quadratically,
    // so this usually costs one step) to leave fixed geometry and exact
    // dimensions exact to rounding; a stall below the tolerance is fine.
    let target = (ctx.tol * 1e-3).max(1e-14 * ctx.scale);
    // Bounded unknowns (curve parameters, limited motions) at the end of
    // their range that a step would push outward are left out of that step
    // (an active set for the bounds).
    let bounded: Vec<(usize, f64, f64)> = comp
        .vars
        .iter()
        .enumerate()
        .filter_map(|(c, &g)| ctx.eqs.bounds(g).map(|(lo, hi)| (c, lo, hi)))
        .collect();
    let mut dcol = comp.dcol.clone();
    let mut iterations = 0;
    for it in 0..ctx.max_iterations {
        let res = max_abs(&work.f);
        if res <= target {
            return Run {
                converged: true,
                iterations: it,
                residual: res,
            };
        }
        if need_jac {
            let mut f = std::mem::take(&mut work.f);
            ctx.eqs
                .evaluate(comp, params, ctx.scale, &mut f, Some(&mut work.jac));
            work.f = f;
            dcol.copy_from_slice(&comp.dcol);
            comp.plan
                .fill(&work.jac, &dcol, &mut work.factor, &mut work.w, false);
            max_diag = work
                .factor
                .adiag
                .iter()
                .fold(0.0, |m: f64, &d| m.max(d))
                .max(1e-300);
            if mu < 0.0 {
                mu = damping * max_diag;
            }
            need_jac = false;
        }
        work.factor.factor(sym, mu, 1e-14);
        work.step(comp, &dcol, None);
        loop {
            let mut changed = false;
            for &(c, lo, hi) in &bounded {
                let x = params[comp.vars[c]];
                let outward = (x <= lo && work.dx[c] < 0.0) || (x >= hi && work.dx[c] > 0.0);
                if dcol[c] != 0.0 && outward {
                    dcol[c] = 0.0;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            comp.plan
                .fill(&work.jac, &dcol, &mut work.factor, &mut work.w, false);
            work.factor.factor(sym, mu, 1e-14);
            work.step(comp, &dcol, None);
        }
        let pred = fn2
            - (0..work.f.len())
                .map(|i| {
                    let v = work.f[i] + work.jac_times(i, &work.dx);
                    v * v
                })
                .sum::<f64>();
        for (k, &g) in comp.vars.iter().enumerate() {
            work.saved[k] = params[g];
            params[g] += work.dx[k];
        }
        clamp(ctx.eqs, params, &comp.vars);
        ctx.eqs
            .evaluate(comp, params, ctx.scale, &mut work.fnew, None);
        let new2 = norm2(&work.fnew);
        let actual = fn2 - new2;
        let rho = if pred > 0.0 { actual / pred } else { -1.0 };
        if new2.is_finite() && actual > 0.0 && rho > 1e-4 {
            if actual < 1e-12 * fn2 {
                slow += 1;
            } else {
                slow = 0;
            }
            std::mem::swap(&mut work.f, &mut work.fnew);
            fn2 = new2;
            need_jac = true;
            mu *= (1.0 - (2.0 * rho - 1.0).powi(3)).max(1.0 / 3.0);
            mu = mu.max(1e-15 * max_diag);
            nu = 2.0;
            if slow >= 3 {
                iterations = it + 1;
                break;
            }
        } else {
            for (k, &g) in comp.vars.iter().enumerate() {
                params[g] = work.saved[k];
            }
            if res <= ctx.tol {
                // Rounding limits further progress; good enough.
                iterations = it + 1;
                break;
            }
            mu *= nu;
            nu *= 2.0;
            if mu > 1e12 * max_diag {
                iterations = it + 1;
                break;
            }
        }
        iterations = it + 1;
    }
    let res = max_abs(&work.f);
    Run {
        converged: res <= ctx.tol,
        iterations,
        residual: res,
    }
}

/// Pulls the goal unknowns (`(column, target)`) toward their targets while
/// the constraints hold. Each step moves the goals as far as the linearized
/// constraints allow (a projection in the weighted metric, with the goals
/// weighted heavily so that the rest of the geometry moves as little as
/// possible), then [`lm`] restores the constraints. A step that does not
/// bring the goals closer is halved (the constraint curvature can make full
/// steps overshoot).
///
/// A drag that gets nowhere from a singular point of the solution set (an
/// arc whose ends lie on two lines and whose centre is held, touching both
/// lines: its radius is free, but the linearized constraints hold it) is
/// taken again from a regular point beside it ([`nudge`], mitcad#1774); it
/// is kept only when it gets the goals nearer than the first try.
pub(crate) fn drag(
    ctx: &Ctx,
    comp: &Component,
    params: &mut [f64],
    work: &mut Work,
    goals: &[(usize, f64)],
) -> Run {
    drag_toward(ctx, comp, params, work, Pull::Points(goals))
}

/// What a drag pulls the goal unknowns toward ([`drag_toward`]).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Pull<'a> {
    /// Each goal unknown (a column of the component and its target) toward
    /// its target.
    Points(&'a [(usize, f64)]),
    /// Three goal unknowns (a point's coordinates, columns of the
    /// component) toward a line (mitcad#4053: the pointer's ray): `origin`
    /// a point of it, `direction` a unit vector along it. The point goes
    /// where the constraints let it lie nearest the line; where they let
    /// it go along at the same distance (a line parallel to the plane it
    /// moves in), it moves there as little as possible.
    Line {
        cols: [usize; 3],
        origin: [f64; 3],
        direction: [f64; 3],
    },
}

impl Pull<'_> {
    /// The goal columns.
    fn columns(&self) -> Vec<usize> {
        match self {
            Pull::Points(goals) => goals.iter().map(|&(c, _)| c).collect(),
            Pull::Line { cols, .. } => cols.to_vec(),
        }
    }

    /// How far the goals are from their targets: the points' distance to
    /// their targets, or the point's to the line.
    fn distance(&self, comp: &Component, params: &[f64]) -> f64 {
        match self {
            Pull::Points(goals) => goals
                .iter()
                .map(|&(c, t)| (t - params[comp.vars[c]]).powi(2))
                .sum::<f64>()
                .sqrt(),
            Pull::Line {
                cols,
                origin,
                direction,
            } => norm2(&line_gap(comp, params, cols, origin, direction)).sqrt(),
        }
    }
}

/// `v` without its part along the unit vector `d`.
fn across(v: [f64; 3], d: &[f64; 3]) -> [f64; 3] {
    let along = v[0] * d[0] + v[1] * d[1] + v[2] * d[2];
    std::array::from_fn(|i| v[i] - along * d[i])
}

/// The way from the point at `cols` to the nearest point of the line
/// through `origin` along the unit vector `direction`.
fn line_gap(
    comp: &Component,
    params: &[f64],
    cols: &[usize; 3],
    origin: &[f64; 3],
    direction: &[f64; 3],
) -> [f64; 3] {
    across(
        std::array::from_fn(|i| origin[i] - params[comp.vars[cols[i]]]),
        direction,
    )
}

/// The eigenvalues of a symmetric 3 x 3 `m` and its eigenvectors (the
/// columns of the second matrix), by Jacobi rotations.
fn eigen3(mut m: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = m[0][1] * m[0][1] + m[0][2] * m[0][2] + m[1][2] * m[1][2];
        let diag = m[0][0] * m[0][0] + m[1][1] * m[1][1] + m[2][2] * m[2][2];
        if off <= 1e-32 * diag || !off.is_finite() {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q] == 0.0 {
                continue;
            }
            // The rotation in the (p, q) plane that zeroes m[p][q].
            let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let sign = if theta >= 0.0 { 1.0 } else { -1.0 };
            let t = sign / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in m.iter_mut().chain(v.iter_mut()) {
                let (a, b) = (row[p], row[q]);
                row[p] = c * a - s * b;
                row[q] = s * a + c * b;
            }
            let (a, b) = (m[p], m[q]);
            for k in 0..3 {
                m[p][k] = c * a[k] - s * b[k];
                m[q][k] = s * a[k] + c * b[k];
            }
        }
    }
    ([m[0][0], m[1][1], m[2][2]], v)
}

/// The eigenvalue of [`line_step`]'s matrix, relative to its largest,
/// below which its direction counts as one the constraints do not let the
/// point go (what is left there is rounding, mitcad#4053).
const LINE_RANK: f64 = 1e-8;

/// Solves `m u = rhs` for a symmetric positive semidefinite 3 x 3 `m` in
/// the directions of its eigenvalues above [`LINE_RANK`] of the largest;
/// `u` has no part in the others (a least-squares solution of least
/// length).
fn solve3(m: [[f64; 3]; 3], rhs: [f64; 3]) -> [f64; 3] {
    let (values, vectors) = eigen3(m);
    let largest = values.iter().fold(0.0, |a: f64, &b| a.max(b));
    let mut u = [0.0; 3];
    if !(largest > 0.0 && largest.is_finite()) {
        return u;
    }
    for (k, &value) in values.iter().enumerate() {
        if value <= LINE_RANK * largest {
            continue;
        }
        let along = (0..3).map(|i| vectors[i][k] * rhs[i]).sum::<f64>() / value;
        for (i, x) in u.iter_mut().enumerate() {
            *x += along * vectors[i][k];
        }
    }
    u
}

/// [`drag`] toward points or a line ([`Pull`], mitcad#4053).
pub(crate) fn drag_toward(
    ctx: &Ctx,
    comp: &Component,
    params: &mut [f64],
    work: &mut Work,
    goal: Pull,
) -> Run {
    let first = lm(ctx, comp, params, work);
    if !first.converged {
        return first;
    }
    let from = goal.distance(comp, params);
    let (mut iterations, reached) = pull(ctx, comp, params, work, goal);
    iterations += first.iterations;
    if from > ctx.tol && from - reached <= 1e-6 * from {
        let kept: Vec<f64> = comp.vars.iter().map(|&v| params[v]).collect();
        nudge(comp, params, NUDGE * ctx.scale);
        let settled = lm(ctx, comp, params, work);
        iterations += settled.iterations;
        let mut better = false;
        if settled.converged {
            let (more, again) = pull(ctx, comp, params, work, goal);
            iterations += more;
            better = again < reached - 0.01 * from;
        }
        if !better {
            for (i, &v) in comp.vars.iter().enumerate() {
                params[v] = kept[i];
            }
        }
    }
    ctx.eqs.evaluate(comp, params, ctx.scale, &mut work.f, None);
    let res = max_abs(&work.f);
    Run {
        converged: res <= ctx.tol,
        iterations,
        residual: res,
    }
}

/// How far [`nudge`] moves the unknowns, relative to the sketch size.
pub(crate) const NUDGE: f64 = 1e-3;

/// Moves every unknown of a component by up to `delta`, by the same
/// pseudo-random amounts every time (mitcad#1774): off a singular point of
/// the solution set, which a solve from there leaves for a regular one
/// beside it.
pub(crate) fn nudge(comp: &Component, params: &mut [f64], delta: f64) {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for &g in &comp.vars {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let unit = (seed >> 11) as f64 / (1u64 << 53) as f64;
        params[g] += delta * (2.0 * unit - 1.0);
    }
}

/// The step of [`pull`] toward a line ([`Pull::Line`], mitcad#4053) into
/// `work.dx`, with the factor of the current Jacobian, and its predicted
/// reduction `(a, b)` of the squared distance (`2 k a - k^2 b` for `k`
/// times the step).
///
/// The step is affine in the pull it is given (`work.step`): the point's
/// part of it is `s0 + B u` for a pull `u` of the point's columns, `B` (3
/// x 3) how far the linearized constraints let the point follow a pull
/// along each axis. The pull is the one whose step takes the point nearest
/// the line, the Gauss-Newton step of the distance: `u` minimizes
/// `|W (r - s0 - B u)|`, `W = I - d dᵀ` (no distance along the line) and
/// `r` the way to the line's origin, so that a line the point can reach
/// in one linear step (a planar or slider joint) is reached in one. The
/// pull has no part in the directions of `Bᵀ W B`'s eigenvalues below
/// [`LINE_RANK`] of its largest: where the point may go along the line at
/// the same distance (the line parallel to the plane it moves in), it
/// stays where it was along it; where the constraints do not let it go,
/// the rounding left in `B` would otherwise be pulled up into a step across
/// them, which the restore takes back while its predicted gain stops the
/// drag short (a turn stopped 3e-4 rad short of the angle nearest the line,
/// mitcad#4053).
fn line_step(
    comp: &Component,
    params: &[f64],
    work: &mut Work,
    dcol: &[f64],
    g: &mut [f64],
    goal: &Pull,
) -> (f64, f64) {
    let Pull::Line {
        cols,
        origin,
        direction,
    } = goal
    else {
        unreachable!("a line goal");
    };
    // The step without a pull (the constraints' own correction), and each
    // axis's pull's part of the step beyond it.
    work.step(comp, dcol, None);
    let base = work.dx.clone();
    let mut basis: [Vec<f64>; 3] = Default::default();
    for (i, &c) in cols.iter().enumerate() {
        g.iter_mut().for_each(|x| *x = 0.0);
        g[c] = 1.0;
        work.step(comp, dcol, Some(g));
        basis[i] = work.dx.iter().zip(&base).map(|(x, b)| x - b).collect();
    }
    let s0: [f64; 3] = std::array::from_fn(|r| base[cols[r]]);
    // `W B`'s columns, and the way to the line after `s0`.
    let wb: [[f64; 3]; 3] =
        std::array::from_fn(|i| across(std::array::from_fn(|r| basis[i][cols[r]]), direction));
    let rest: [f64; 3] = std::array::from_fn(|r| origin[r] - params[comp.vars[cols[r]]] - s0[r]);
    let dot3 = |x: &[f64; 3], y: &[f64; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    // `Bᵀ W B u = Bᵀ W rest` (`W` symmetric and `W W = W`), only in the
    // directions the point may go across the line: a way along the line
    // at the same distance, and one the constraints do not allow (where
    // `B` holds only rounding), are left out.
    let m: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| dot3(&wb[i], &wb[j])));
    let rhs: [f64; 3] = std::array::from_fn(|i| dot3(&wb[i], &rest));
    let u = solve3(m, rhs);
    for (k, x) in work.dx.iter_mut().enumerate() {
        *x = base[k] + (0..3).map(|i| u[i] * basis[i][k]).sum::<f64>();
    }
    // `|W (r - k s)|^2 = |W r|^2 - 2 k (W r).(W s) + k^2 |W s|^2`, and
    // for the least-squares step `(W r).(W s) = |W s|^2`: written with
    // `|W s|^2` only, as the points' pull is, the prediction leaves out
    // the rounding in `s` across the constraints, which the distance
    // across the line (30 mm to a turn's nearest angle) would multiply into
    // a gain no step reaches (a turn stopped 1e-7 rad short, mitcad#4053).
    let ws = across(std::array::from_fn(|r| work.dx[cols[r]]), direction);
    let b = dot3(&ws, &ws);
    (b, b)
}

/// The steps of [`drag`] from where the geometry is: the iterations they
/// took and how far the goals are from their targets after them.
fn pull(
    ctx: &Ctx,
    comp: &Component,
    params: &mut [f64],
    work: &mut Work,
    goal: Pull,
) -> (usize, f64) {
    let sym = &comp.plan.sym;
    let mut iterations = 0;
    let n = comp.vars.len();
    let mut dcol = comp.dcol.clone();
    for c in goal.columns() {
        dcol[c] *= 1e-6;
    }
    let goal_dist = |params: &[f64]| goal.distance(comp, params);
    let mut g = vec![0.0; n];
    let mut good: Vec<f64> = comp.vars.iter().map(|&v| params[v]).collect();
    let mut good_dist = goal_dist(params);
    let mut alpha: f64 = 1.0;
    for _ in 0..60 {
        if good_dist <= ctx.tol {
            break;
        }
        let mut f = std::mem::take(&mut work.f);
        ctx.eqs
            .evaluate(comp, params, ctx.scale, &mut f, Some(&mut work.jac));
        work.f = f;
        comp.plan
            .fill(&work.jac, &dcol, &mut work.factor, &mut work.w, false);
        let max_diag = work
            .factor
            .adiag
            .iter()
            .fold(0.0, |m: f64, &d| m.max(d))
            .max(1e-300);
        // A tiny shift: the goals' weights make parts of the Gram matrix
        // small, and a larger shift would bend the projection.
        work.factor.factor(sym, 1e-15 * max_diag, 1e-14);
        // The step, and `(a, b)`: the reduction of the squared goal
        // distance predicted for `k` times it is `2 k a - k^2 b`.
        let (a, b) = match goal {
            Pull::Points(goals) => {
                g.iter_mut().for_each(|x| *x = 0.0);
                for &(c, t) in goals {
                    g[c] = t - params[comp.vars[c]];
                }
                work.step(comp, &dcol, Some(&g));
                // A projected gradient step `s = k P g`: `2 g.s - |s|^2 =
                // (2k - k^2) |P g|^2`. (Written with `|P g|^2` only, it
                // does not depend on the part of `g` that the constraints
                // cannot follow.)
                let pg2: f64 = goals.iter().map(|&(c, _)| work.dx[c] * work.dx[c]).sum();
                (pg2, pg2)
            }
            Pull::Line { .. } => line_step(comp, params, work, &dcol, &mut g, &goal),
        };
        // Limit the step so that the linearization stays meaningful.
        let len = max_abs(&work.dx);
        let limit = 0.25 * ctx.scale;
        let k = alpha * if len > limit { limit / len } else { 1.0 };
        if k * len <= ctx.tol {
            break;
        }
        let pred = 2.0 * k * a - k * k * b;
        for (i, &v) in comp.vars.iter().enumerate() {
            params[v] += k * work.dx[i];
        }
        clamp(ctx.eqs, params, &comp.vars);
        let run = lm(ctx, comp, params, work);
        iterations += run.iterations + 1;
        let d = goal_dist(params);
        // Sufficient decrease; an overshooting (oscillating) step is halved.
        // Toward a line the point may stay far from it (a turn's nearest
        // angle): there the restore's error, up to the tolerance across the
        // constraints, changes the squared distance by up to `2 d tol`, more
        // than the last steps gain, and is not counted against a step
        // (mitcad#4053: a turn stopped 5e-7 rad short of the nearest angle).
        let noise = match goal {
            Pull::Line { .. } => 2.0 * good_dist * ctx.tol,
            Pull::Points(_) => 0.0,
        };
        if run.converged && good_dist * good_dist - d * d > 0.25 * pred - noise {
            for (i, &v) in comp.vars.iter().enumerate() {
                good[i] = params[v];
            }
            good_dist = d;
            alpha = (2.0 * alpha).min(1.0);
        } else {
            for (i, &v) in comp.vars.iter().enumerate() {
                params[v] = good[i];
            }
            alpha *= 0.5;
            if alpha < 1e-3 {
                break;
            }
        }
    }
    (iterations, good_dist)
}

impl System {
    pub(crate) fn ensure_prepared(&mut self) {
        if self.prepared.is_none() {
            self.prepared = Some(prepare(self));
        }
        let params = std::mem::take(&mut self.params);
        if let Some(p) = &mut self.prepared {
            p.refresh_fixed(&params);
        }
        self.params = params;
    }

    /// Solves all constraints, moving the geometry as little as possible.
    ///
    /// Parts of the sketch that are independent of each other are solved
    /// separately; a part that fails (contradiction or no solution) is left
    /// where it was, the others are solved.
    pub fn solve(&mut self, opts: &SolveOptions) -> SolveResult {
        self.run(opts, &[])
    }

    /// Moves the goals toward their targets as far as the constraints allow
    /// (constraints are hard, goals soft), moving other geometry as little
    /// as possible. Used while the user drags geometry: call it for each
    /// pointer position.
    pub fn drag(&mut self, goals: &[DragGoal], opts: &SolveOptions) -> SolveResult {
        self.run(opts, goals)
    }

    fn run(&mut self, opts: &SolveOptions, goals: &[DragGoal]) -> SolveResult {
        let classes = self.point_classes();
        let (dir_conflicts, _) = direction::check(self, &classes);
        if !dir_conflicts.is_empty() {
            return SolveResult {
                status: SolveStatus::Conflicting,
                iterations: 0,
                residual: self.residual(),
                conflicts: dir_conflicts,
                degenerate: Vec::new(),
            };
        }
        self.ensure_prepared();
        let mut prep = self.prepared.take().expect("prepared");
        let result = self.run_prepared(&mut prep, opts, goals);
        self.prepared = Some(prep);
        result
    }

    /// Goal unknowns and targets.
    fn goal_params(&self, goals: &[DragGoal]) -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        for g in goals {
            match *g {
                DragGoal::Point { point, target } => {
                    if let Ok(p) = self.pidx(point) {
                        let d = self.pd(p);
                        out.push((d.x, target[0]));
                        out.push((d.y, target[1]));
                    }
                }
                DragGoal::Radius { entity, target } => match self.ent(entity) {
                    Ok(EntityData::Circle { r, .. }) => out.push((*r, target)),
                    // An ellipse's minor radius (mitcad#3899).
                    Ok(EntityData::Ellipse { b, .. }) => out.push((*b, target)),
                    // An elliptical arc's ends keep their ellipse
                    // parameters as far as the constraints allow: they
                    // stay at the same place on the ellipse as it grows,
                    // so the arc keeps its sweep.
                    Ok(EntityData::EllipticalArc { b, ts, te, .. }) => {
                        out.push((*b, target));
                        out.push((*ts, self.params[*ts]));
                        out.push((*te, self.params[*te]));
                    }
                    _ => {}
                },
            }
        }
        out
    }

    fn run_prepared(
        &mut self,
        prep: &mut Prepared,
        opts: &SolveOptions,
        goals: &[DragGoal],
    ) -> SolveResult {
        let scale = self.scale();
        let tol = opts.tolerance * scale;
        let goal_params = self.goal_params(goals);
        // Goals on unknowns without equations move freely.
        for &(g, t) in &goal_params {
            if prep.free.contains(&g) {
                self.params[g] = t;
            }
        }
        // Continuation: large dimension changes are applied in steps.
        let mut changed: Vec<(usize, f64, f64)> = Vec::new();
        let mut steps = 1usize;
        for (i, rec) in self.live_constraints() {
            let Some(v) = rec.def.value() else { continue };
            let last = rec.last_value;
            if (v - last).abs() <= tol {
                continue;
            }
            changed.push((i, last, v));
            let n = if rec.def.is_angular() {
                ((v - last).abs() / (std::f64::consts::PI / 8.0)).ceil()
            } else {
                ((v - last).abs() / (0.3 * v.abs().max(last.abs()).max(1e-6 * scale))).ceil()
            };
            steps = steps.max(n as usize);
        }
        if !opts.continuation {
            steps = 1;
        }
        let steps = steps.min(16);
        let start = self.params.clone();
        let mut result = self.run_steps(prep, opts, scale, tol, &goal_params, &changed, steps);
        if result.status != SolveStatus::Converged && steps > 1 {
            // Retry in one step from the original geometry.
            self.params.clone_from(&start);
            result = self.run_steps(prep, opts, scale, tol, &goal_params, &changed, 1);
        }
        // Dimensions that now hold (also in the parts that did solve when
        // another part failed) are the start of the next continuation.
        for (i, _, v) in changed {
            let Some(rec) = self.constraints[i].as_ref() else {
                continue;
            };
            let limit = if rec.def.is_angular() {
                10.0 * opts.tolerance
            } else {
                10.0 * tol
            };
            let holds = self
                .measure_rec(rec)
                .is_some_and(|m| (m - v).abs() <= limit);
            if holds && let Some(rec) = self.constraints[i].as_mut() {
                rec.last_value = v;
            }
        }
        if result.status == SolveStatus::Converged {
            result.degenerate = self.degenerate(scale);
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn run_steps(
        &mut self,
        prep: &mut Prepared,
        opts: &SolveOptions,
        scale: f64,
        tol: f64,
        goal_params: &[(usize, f64)],
        changed: &[(usize, f64, f64)],
        steps: usize,
    ) -> SolveResult {
        let mut result = SolveResult {
            status: SolveStatus::Converged,
            iterations: 0,
            residual: 0.0,
            conflicts: Vec::new(),
            degenerate: Vec::new(),
        };
        let start = self.params.clone();
        // Each arc stays on its branch (mitcad#1774): a step after which an
        // arc lies on the other side of its chord is taken again in halves,
        // up to `MAX_SPLITS` times in all.
        let mut sides = self.arc_sides();
        let mut done = 0.0;
        let base = 1.0 / steps as f64;
        let mut step = base;
        let mut splits = 0;
        while done < 1.0 {
            let t = if done + step >= 1.0 - 1e-12 {
                1.0
            } else {
                done + step
            };
            for &(c, from, to) in changed {
                prep.update_values(c, from + (to - from) * t);
            }
            let before = self.params.clone();
            result = self.solve_components(prep, opts, scale, tol, goal_params, &start);
            if result.status != SolveStatus::Converged {
                break;
            }
            let now = self.arc_sides();
            if !changed.is_empty() && splits < MAX_SPLITS && flipped(&sides, &now) {
                self.params = before;
                step /= 2.0;
                splits += 1;
                continue;
            }
            sides = now;
            step = (2.0 * step).min(base);
            done = t;
        }
        // Leave the prepared values at the targets.
        for &(c, _, to) in changed {
            prep.update_values(c, to);
        }
        result
    }

    fn solve_components(
        &mut self,
        prep: &Prepared,
        opts: &SolveOptions,
        scale: f64,
        tol: f64,
        goal_params: &[(usize, f64)],
        rollback: &[f64],
    ) -> SolveResult {
        let eqs = SketchEquations {
            prep,
            pkind: &self.pkind,
        };
        let ctx = Ctx {
            eqs: &eqs,
            scale,
            tol,
            max_iterations: opts.max_iterations,
        };
        let mut status = SolveStatus::Converged;
        let mut iterations = 0;
        let mut residual: f64 = 0.0;
        let mut conflicts = Vec::new();
        let mut params = std::mem::take(&mut self.params);
        for comp in &prep.comps {
            let goals: Vec<(usize, f64)> = goal_params
                .iter()
                .filter_map(|&(g, t)| comp.vars.binary_search(&g).ok().map(|c| (c, t)))
                .collect();
            let mut work = Work::new(comp);
            let run = if goals.is_empty() {
                lm(&ctx, comp, &mut params, &mut work)
            } else {
                drag(&ctx, comp, &mut params, &mut work, &goals)
            };
            iterations = iterations.max(run.iterations);
            residual = residual.max(run.residual);
            if !run.converged {
                // Explain the failure at the least-squares point, then put the
                // component back where it was.
                let deps =
                    analysis::component_dependencies(&eqs, comp, &params, scale, &mut work, false);
                let found: Vec<Dependency> =
                    analysis::to_dependencies(prep, comp, &deps.dependent, scale, true);
                if found.is_empty() {
                    if status == SolveStatus::Converged {
                        status = SolveStatus::NotConverged;
                    }
                } else {
                    status = SolveStatus::Conflicting;
                    conflicts.extend(found);
                }
                for &g in &comp.vars {
                    params[g] = rollback[g];
                }
            }
        }
        self.params = params;
        conflicts.sort_by_key(|d: &Dependency| d.constraint);
        SolveResult {
            status,
            iterations,
            residual,
            conflicts,
            degenerate: Vec::new(),
        }
    }

    /// The side of its chord each arc lies on (mitcad#1774): the sine of its
    /// sweep, `cross(s - c, e - c) / r^2`, by entity index; positive for an
    /// arc shorter than a half circle, negative for a longer one.
    fn arc_sides(&self) -> Vec<(usize, f64)> {
        self.entities
            .iter()
            .enumerate()
            .filter_map(|(i, r)| match r.as_ref()?.data {
                EntityData::Arc { c, s, e } => {
                    let (c, s, e) = (self.xy(c), self.xy(s), self.xy(e));
                    let (a, b) = (s.sub(c), e.sub(c));
                    let r2 = a.dot(a);
                    (r2 > 0.0).then(|| (i, a.cross(b) / r2))
                }
                _ => None,
            })
            .collect()
    }

    /// Lines of (nearly) zero length and circles or arcs of zero radius.
    fn degenerate(&self, scale: f64) -> Vec<EntityId> {
        let eps = 1e-7 * scale;
        let mut out = Vec::new();
        for (i, r) in self.entities.iter().enumerate() {
            let Some(r) = r else { continue };
            let small = match r.data {
                EntityData::Line { p1, p2 } => self.xy(p2).sub(self.xy(p1)).norm() < eps,
                EntityData::Circle { r, .. } => self.params[r].abs() < eps,
                EntityData::Arc { c, s, .. } => self.xy(s).sub(self.xy(c)).norm() < eps,
                _ => false,
            };
            if small {
                out.push(EntityId(i as u32));
            }
        }
        out
    }

    /// The constraints whose equations the current geometry does not
    /// satisfy within `tolerance` (millimetres), ascending.
    pub fn violated(&mut self, tolerance: f64) -> Vec<ConstraintId> {
        self.ensure_prepared();
        let prep = self.prepared.as_ref().expect("prepared");
        let scale = self.scale();
        let mut out = std::collections::BTreeSet::new();
        for comp in &prep.comps {
            let mut f = vec![0.0; comp.eqs.len()];
            evaluate(prep, comp, &self.params, scale, &mut f, None);
            for (&ei, r) in comp.eqs.iter().zip(&f) {
                if r.abs() > tolerance
                    && let Some(c) = prep.eqs[ei].constraint()
                {
                    out.insert(c);
                }
            }
        }
        out.into_iter().map(|c| ConstraintId(c as u32)).collect()
    }

    /// Largest residual of the current geometry (millimetres).
    pub fn residual(&mut self) -> f64 {
        self.ensure_prepared();
        let prep = self.prepared.as_ref().expect("prepared");
        let scale = self.scale();
        let mut res: f64 = 0.0;
        for comp in &prep.comps {
            let mut f = vec![0.0; comp.eqs.len()];
            evaluate(prep, comp, &self.params, scale, &mut f, None);
            res = res.max(max_abs(&f));
        }
        res
    }
}
