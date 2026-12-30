// SPDX-License-Identifier: MIT
//! Sparse linear algebra for the Gram matrix `G = J D J^T` of the residual
//! Jacobian `J` (rows: equations, columns: variables, `D`: inverse variable
//! weights).
//!
//! `G` is symmetric positive semidefinite. It is factored as `L diag(d) L^T`
//! with a left-looking sparse algorithm in an elimination order that is either
//! chosen by a minimum degree heuristic (to keep fill small, for solving) or
//! given (equation creation order, for the rank analysis). Pivots that fall
//! below a relative tolerance are skipped: the row is then linearly dependent
//! on the rows eliminated before it, and its solution component is zero.
//! These are textbook methods (Cholesky factorization of a Gram matrix,
//! minimum degree ordering by graph elimination).

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::{Arc, Mutex};

/// Sparse matrix in compressed row form.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rows {
    pub ptr: Vec<usize>,
    pub col: Vec<usize>,
    pub val: Vec<f64>,
}

impl Rows {
    pub fn row(&self, i: usize) -> (&[usize], &[f64]) {
        let (s, e) = (self.ptr[i], self.ptr[i + 1]);
        (&self.col[s..e], &self.val[s..e])
    }
    pub fn n_rows(&self) -> usize {
        self.ptr.len().saturating_sub(1)
    }
}

/// Elimination order and the nonzero pattern of `L`.
#[derive(Clone, Debug)]
pub(crate) struct Symbolic {
    /// Original index to elimination position.
    pub pos: Vec<usize>,
    /// Column pointers of `L` (position numbering).
    pub lp: Vec<usize>,
    /// Row positions of the below-diagonal entries of each column, ascending.
    pub li: Vec<usize>,
    /// For each row position: the columns `k` that have an entry in this row,
    /// with the slot of that entry, ascending in `k`.
    pub rows: Vec<Vec<(usize, usize)>>,
}

impl Symbolic {
    /// Symbolic factorization in a minimum degree order.
    pub fn min_degree(adj: &[Vec<usize>]) -> Symbolic {
        eliminate(adj, None)
    }

    /// Symbolic factorization in the given order (`order[k]` is eliminated
    /// `k`th).
    pub fn with_order(adj: &[Vec<usize>], order: &[usize]) -> Symbolic {
        eliminate_in_order(adj, order)
    }

    pub fn n(&self) -> usize {
        self.pos.len()
    }

    /// Slot of the entry for the original indices `a != b`.
    pub fn slot(&self, a: usize, b: usize) -> Option<usize> {
        let (pa, pb) = (self.pos[a], self.pos[b]);
        let (c, r) = if pa < pb { (pa, pb) } else { (pb, pa) };
        let s = self.lp[c];
        self.li[s..self.lp[c + 1]]
            .binary_search(&r)
            .ok()
            .map(|k| s + k)
    }

    pub fn nnz(&self) -> usize {
        self.li.len()
    }

    /// Slot of the entry in column position `c`, row position `r > c`.
    fn slot_at(&self, c: usize, r: usize) -> Option<usize> {
        let s = self.lp[c];
        self.li[s..self.lp[c + 1]]
            .binary_search(&r)
            .ok()
            .map(|k| s + k)
    }
}

/// The pattern of `L` for a given order from the elimination tree (Liu):
/// a column's pattern is its node's neighbours eliminated after it with
/// the patterns of its children, the columns whose first entry below the
/// diagonal is in its row. The same `Symbolic` as [`eliminate`] with the
/// order, in time of the pattern's size: simulating the elimination on the
/// graph merged neighbour lists over and over, and a sketch whose
/// projections gave a nearly dense pattern (1 174 rows, 640 000 entries)
/// took 0.6 s on it in each of three sketches of one design (mitcad#878).
fn eliminate_in_order(adj: &[Vec<usize>], order: &[usize]) -> Symbolic {
    let n = adj.len();
    let mut pos = vec![usize::MAX; n];
    for (k, &v) in order.iter().enumerate() {
        pos[v] = k;
    }
    let mut mark = vec![usize::MAX; n];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut lp = Vec::with_capacity(n + 1);
    let mut li: Vec<usize> = Vec::new();
    lp.push(0);
    for (k, &v) in order.iter().enumerate() {
        let start = li.len();
        mark[k] = k;
        for &a in &adj[v] {
            let p = pos[a];
            if p > k && mark[p] != k {
                mark[p] = k;
                li.push(p);
            }
        }
        for &c in &children[k] {
            for q in lp[c]..lp[c + 1] {
                let p = li[q];
                if p > k && mark[p] != k {
                    mark[p] = k;
                    li.push(p);
                }
            }
        }
        li[start..].sort_unstable();
        if let Some(&parent) = li.get(start) {
            children[parent].push(k);
        }
        lp.push(li.len());
    }
    let mut rows = vec![Vec::new(); n];
    for k in 0..n {
        for (p, &r) in li.iter().enumerate().take(lp[k + 1]).skip(lp[k]) {
            rows[r].push((k, p));
        }
    }
    Symbolic { pos, lp, li, rows }
}

/// Simulates Gaussian elimination on the graph `adj` (symmetric, without
/// self loops). The neighbours of a node when it is eliminated are the
/// pattern of its column in `L`.
fn eliminate(adj: &[Vec<usize>], order: Option<&[usize]>) -> Symbolic {
    let n = adj.len();
    let mut g: Vec<Vec<usize>> = adj.to_vec();
    let mut alive = vec![true; n];
    let mut mark = vec![usize::MAX; n];
    let mut pos = vec![usize::MAX; n];
    let mut structs: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut heap = BinaryHeap::new();
    if order.is_none() {
        for (v, nb) in g.iter().enumerate() {
            heap.push(Reverse((nb.len(), v)));
        }
    }
    for step in 0..n {
        let v = match order {
            Some(o) => o[step],
            None => loop {
                let Reverse((d, v)) = heap.pop().expect("heap holds every live node");
                if alive[v] && d == g[v].len() {
                    break v;
                }
            },
        };
        alive[v] = false;
        pos[v] = step;
        let nb = std::mem::take(&mut g[v]);
        for &a in &nb {
            let list = &mut g[a];
            list.retain(|&x| x != v);
            for &x in list.iter() {
                mark[x] = a;
            }
            for &x in &nb {
                if x != a && mark[x] != a {
                    list.push(x);
                    mark[x] = a;
                }
            }
            if order.is_none() {
                heap.push(Reverse((list.len(), a)));
            }
        }
        structs.push(nb);
    }
    let mut lp = Vec::with_capacity(n + 1);
    let mut li = Vec::new();
    lp.push(0);
    for nb in &structs {
        let start = li.len();
        li.extend(nb.iter().map(|&x| pos[x]));
        li[start..].sort_unstable();
        lp.push(li.len());
    }
    let mut rows = vec![Vec::new(); n];
    for k in 0..n {
        for (p, &r) in li.iter().enumerate().take(lp[k + 1]).skip(lp[k]) {
            rows[r].push((k, p));
        }
    }
    Symbolic { pos, lp, li, rows }
}

/// Numeric `L diag(d) L^T` factor. `ax` and `adiag` hold the matrix to be
/// factored (lower entries at their slots, diagonal by position).
#[derive(Clone, Debug)]
pub(crate) struct Factor {
    pub ax: Vec<f64>,
    pub adiag: Vec<f64>,
    pub lx: Vec<f64>,
    pub d: Vec<f64>,
    pub skipped: Vec<bool>,
    work: Vec<f64>,
}

impl Factor {
    pub fn new(sym: &Symbolic) -> Factor {
        let n = sym.n();
        Factor {
            ax: vec![0.0; sym.nnz()],
            adiag: vec![0.0; n],
            lx: vec![0.0; sym.nnz()],
            d: vec![0.0; n],
            skipped: vec![false; n],
            work: vec![0.0; n],
        }
    }

    /// Factors `A + shift I`. A pivot below `tol` times its original diagonal
    /// is skipped. Returns the number of skipped pivots.
    pub fn factor(&mut self, sym: &Symbolic, shift: f64, tol: f64) -> usize {
        self.factor_limited(sym, shift, tol, usize::MAX)
    }

    /// Like [`Factor::factor`], and once `max_rank` pivots are accepted every
    /// later row is skipped. For a Gram matrix `J J^T` with `max_rank` the
    /// number of columns of `J` this is exact: the accepted rows then span
    /// the whole column space, so every later row depends on them, whatever
    /// rounding error in an ill-conditioned factorization makes of its pivot.
    pub fn factor_limited(
        &mut self,
        sym: &Symbolic,
        shift: f64,
        tol: f64,
        max_rank: usize,
    ) -> usize {
        self.factor_against(sym, shift, None, tol, max_rank)
    }

    /// Like [`Factor::factor_limited`], with the pivot tolerance relative to
    /// `reference` (by position) instead of the diagonal: the rank analysis
    /// factors rows shortened by known columns, whose pivots still count
    /// against their full length (mitcad#883).
    pub fn factor_against(
        &mut self,
        sym: &Symbolic,
        shift: f64,
        reference: Option<&[f64]>,
        tol: f64,
        max_rank: usize,
    ) -> usize {
        let n = sym.n();
        let y = &mut self.work;
        let mut skipped = 0;
        let mut accepted = 0;
        for j in 0..n {
            let (s, e) = (sym.lp[j], sym.lp[j + 1]);
            for p in s..e {
                y[sym.li[p]] = self.ax[p];
            }
            let mut dj = self.adiag[j] + shift;
            let reference = reference.map_or(dj, |r| r[j] + shift);
            for &(k, pk) in &sym.rows[j] {
                let ljk = self.lx[pk];
                if ljk == 0.0 {
                    continue;
                }
                let f = ljk * self.d[k];
                dj -= ljk * f;
                for p in pk + 1..sym.lp[k + 1] {
                    y[sym.li[p]] -= self.lx[p] * f;
                }
            }
            if reference > 0.0 && dj > tol * reference && accepted < max_rank {
                accepted += 1;
                self.skipped[j] = false;
                self.d[j] = dj;
                let inv = 1.0 / dj;
                for p in s..e {
                    let r = sym.li[p];
                    self.lx[p] = y[r] * inv;
                    y[r] = 0.0;
                }
            } else {
                skipped += 1;
                self.skipped[j] = true;
                self.d[j] = 0.0;
                for p in s..e {
                    self.lx[p] = 0.0;
                    y[sym.li[p]] = 0.0;
                }
            }
        }
        skipped
    }

    /// Solves `L z = b` in place (position numbering).
    pub fn forward(&self, sym: &Symbolic, b: &mut [f64]) {
        for j in 0..sym.n() {
            let z = b[j];
            if z != 0.0 {
                for p in sym.lp[j]..sym.lp[j + 1] {
                    b[sym.li[p]] -= self.lx[p] * z;
                }
            }
        }
    }

    /// Solves `(L diag(d) L^T) x = b` in place (position numbering); skipped
    /// pivots give zero components.
    pub fn solve(&self, sym: &Symbolic, b: &mut [f64]) {
        self.forward(sym, b);
        for (j, x) in b.iter_mut().enumerate().take(sym.n()) {
            *x = if self.skipped[j] { 0.0 } else { *x / self.d[j] };
        }
        for j in (0..sym.n()).rev() {
            if self.skipped[j] {
                b[j] = 0.0;
                continue;
            }
            let mut s = b[j];
            for p in sym.lp[j]..sym.lp[j + 1] {
                s -= self.lx[p] * b[sym.li[p]];
            }
            b[j] = s;
        }
    }

    /// The entries of the inverse `Z` of the factored matrix on the
    /// pattern of `L` (a selected inverse, mitcad#677), restricted to the
    /// accepted pivots: rows and columns of skipped pivots are zero, so
    /// `b^T Z b` is what [`Factor::forward`] gives as
    /// `sum (L^-1 b)_j^2 / d_j` over the accepted `j`. Returns the diagonal
    /// (by position) and the entries below it (at `L`'s slots).
    ///
    /// The textbook recursion (Takahashi's equations) from the last column
    /// back: `Z_ij = -sum_k L_kj Z_ik` over the rows `k` of column `j`, and
    /// `Z_jj = 1/d_j - sum_k L_kj Z_kj`. Every pair of rows of a column lies
    /// in the pattern (the filled graph makes them a clique), so the cost is
    /// the sum of the squared column counts, linear for a banded or
    /// tree-like matrix where forward solves for many right-hand sides cost
    /// a full pass each.
    pub fn selected_inverse(&self, sym: &Symbolic) -> (Vec<f64>, Vec<f64>) {
        let n = sym.n();
        let mut zdiag = vec![0.0; n];
        let mut zx = vec![0.0; sym.nnz()];
        let mut col: Vec<f64> = Vec::new();
        for j in (0..n).rev() {
            if self.skipped[j] {
                continue;
            }
            let (s, e) = (sym.lp[j], sym.lp[j + 1]);
            // Z between the later rows of the column, from earlier passes.
            let z = |zdiag: &[f64], zx: &[f64], a: usize, b: usize| -> f64 {
                if a == b {
                    return zdiag[a];
                }
                let (c, r) = if a < b { (a, b) } else { (b, a) };
                sym.slot_at(c, r).map_or(0.0, |p| zx[p])
            };
            col.clear();
            for p in s..e {
                let i = sym.li[p];
                let mut v = 0.0;
                for q in s..e {
                    let l = self.lx[q];
                    if l != 0.0 {
                        v -= l * z(&zdiag, &zx, i, sym.li[q]);
                    }
                }
                col.push(v);
            }
            let mut dj = 1.0 / self.d[j];
            for (k, p) in (s..e).enumerate() {
                zx[p] = col[k];
                dj -= self.lx[p] * col[k];
            }
            zdiag[j] = dj;
        }
        (zdiag, zx)
    }
}

/// Precomputed assembly of `G = J D J^T` into a factor.
#[derive(Clone, Debug)]
pub(crate) struct GramPlan {
    pub sym: Symbolic,
    /// For each row `i`: the rows `j` eliminated after `i` that share a
    /// column with it, and the slot of `G[i][j]`.
    pairs: Vec<Vec<(usize, usize)>>,
}

impl GramPlan {
    /// `row_cols[i]` lists the columns of row `i` (no duplicates).
    /// `order: None` chooses a minimum degree order.
    pub fn new(row_cols: &[Vec<usize>], n_cols: usize, order: Option<&[usize]>) -> GramPlan {
        let m = row_cols.len();
        let mut col_rows = vec![Vec::new(); n_cols];
        for (i, cols) in row_cols.iter().enumerate() {
            for &c in cols {
                col_rows[c].push(i);
            }
        }
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); m];
        let mut mark = vec![usize::MAX; m];
        for (i, cols) in row_cols.iter().enumerate() {
            mark[i] = i;
            for &c in cols {
                for &j in &col_rows[c] {
                    if mark[j] != i {
                        mark[j] = i;
                        adj[i].push(j);
                    }
                }
            }
        }
        let sym = match order {
            Some(o) => Symbolic::with_order(&adj, o),
            None => Symbolic::min_degree(&adj),
        };
        let mut pairs = vec![Vec::new(); m];
        for (i, nb) in adj.iter().enumerate() {
            for &j in nb {
                if sym.pos[j] > sym.pos[i] {
                    let slot = sym.slot(i, j).expect("Gram entry lies in the pattern");
                    pairs[i].push((j, slot));
                }
            }
        }
        GramPlan { sym, pairs }
    }

    /// Writes `G = J diag(dcol) J^T` into `f.ax` and `f.adiag`. With
    /// `normalize`, rows of `J` are scaled to unit length first (zero rows
    /// stay zero).
    pub fn fill(
        &self,
        jac: &Rows,
        dcol: &[f64],
        f: &mut Factor,
        w: &mut Vec<f64>,
        normalize: bool,
    ) {
        w.clear();
        w.resize(dcol.len(), 0.0);
        f.ax.iter_mut().for_each(|x| *x = 0.0);
        for i in 0..jac.n_rows() {
            let (ci, vi) = jac.row(i);
            let mut diag = 0.0;
            for (&c, &v) in ci.iter().zip(vi) {
                let wv = v * dcol[c];
                w[c] = wv;
                diag += v * wv;
            }
            f.adiag[self.sym.pos[i]] = diag;
            for &(j, slot) in &self.pairs[i] {
                let (cj, vj) = jac.row(j);
                let mut s = 0.0;
                for (&c, &v) in cj.iter().zip(vj) {
                    s += v * w[c];
                }
                f.ax[slot] = s;
            }
            for &c in ci {
                w[c] = 0.0;
            }
        }
        if normalize {
            let sym = &self.sym;
            for j in 0..sym.n() {
                for p in sym.lp[j]..sym.lp[j + 1] {
                    let den = (f.adiag[j] * f.adiag[sym.li[p]]).sqrt();
                    f.ax[p] = if den > 0.0 { f.ax[p] / den } else { 0.0 };
                }
            }
            for d in &mut f.adiag {
                *d = if *d > 0.0 { 1.0 } else { 0.0 };
            }
        }
    }
}

// Plans shared between systems of the same structure (mitcad#677).

/// The structure a plan is made for: the columns of every row, the column
/// count and the order.
#[derive(PartialEq)]
struct PlanKey {
    n_cols: usize,
    order: Option<Vec<usize>>,
    ptr: Vec<usize>,
    cols: Vec<usize>,
}

/// Recently made plans, the latest first. A sketch is solved from a new
/// system for every edit and drag step, with the same equations as the
/// step before; the plan (the minimum degree order and the symbolic
/// factorization) depends on their structure only, so it is taken from
/// here instead of being made again.
static PLANS: Mutex<Vec<(PlanKey, Arc<GramPlan>)>> = Mutex::new(Vec::new());
/// How many plans are kept.
const PLANS_KEPT: usize = 32;
/// Smaller systems make their plans each time: it costs less than a
/// cache entry.
const PLAN_SHARED_ROWS: usize = 64;

impl GramPlan {
    /// [`GramPlan::new`], or the same plan made earlier for the same
    /// structure (by this or another system).
    pub fn shared(
        row_cols: &[Vec<usize>],
        n_cols: usize,
        order: Option<&[usize]>,
    ) -> Arc<GramPlan> {
        if row_cols.len() < PLAN_SHARED_ROWS {
            return Arc::new(GramPlan::new(row_cols, n_cols, order));
        }
        let mut ptr = Vec::with_capacity(row_cols.len() + 1);
        let mut cols = Vec::new();
        ptr.push(0);
        for r in row_cols {
            cols.extend_from_slice(r);
            ptr.push(cols.len());
        }
        let key = PlanKey {
            n_cols,
            order: order.map(<[usize]>::to_vec),
            ptr,
            cols,
        };
        {
            let mut plans = PLANS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(k) = plans.iter().position(|(k, _)| *k == key) {
                let hit = plans.remove(k);
                let plan = Arc::clone(&hit.1);
                plans.insert(0, hit);
                return plan;
            }
        }
        let plan = Arc::new(GramPlan::new(row_cols, n_cols, order));
        let mut plans = PLANS.lock().unwrap_or_else(|e| e.into_inner());
        plans.insert(0, (key, Arc::clone(&plan)));
        plans.truncate(PLANS_KEPT);
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dense_from(row_cols: &[Vec<usize>], vals: &[Vec<f64>], n: usize) -> Vec<Vec<f64>> {
        let mut j = vec![vec![0.0; n]; row_cols.len()];
        for (i, cols) in row_cols.iter().enumerate() {
            for (k, &c) in cols.iter().enumerate() {
                j[i][c] = vals[i][k];
            }
        }
        j
    }

    fn rows_of(row_cols: &[Vec<usize>], vals: &[Vec<f64>]) -> Rows {
        let mut r = Rows {
            ptr: vec![0],
            ..Rows::default()
        };
        for (cols, v) in row_cols.iter().zip(vals) {
            r.col.extend(cols);
            r.val.extend(v);
            r.ptr.push(r.col.len());
        }
        r
    }

    /// Pseudo-random sparse system: solving G x = b must match a dense check.
    #[test]
    fn solves_random_spd_systems() {
        let mut seed = 12345u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 10_000) as f64 / 10_000.0
        };
        for &(m, n) in &[(5usize, 9usize), (30, 40), (60, 60)] {
            let mut row_cols = Vec::new();
            let mut vals = Vec::new();
            for i in 0..m {
                let mut cols = vec![i % n, (i * 7 + 3) % n, (i * 13 + 5) % n];
                cols.sort_unstable();
                cols.dedup();
                vals.push(cols.iter().map(|_| rnd() - 0.5).collect::<Vec<_>>());
                row_cols.push(cols);
            }
            let jd = dense_from(&row_cols, &vals, n);
            let jac = rows_of(&row_cols, &vals);
            let dcol: Vec<f64> = (0..n).map(|_| 0.5 + rnd()).collect();
            for order in [None, Some((0..m).collect::<Vec<_>>())] {
                let plan = GramPlan::new(&row_cols, n, order.as_deref());
                let mut f = Factor::new(&plan.sym);
                let mut w = Vec::new();
                plan.fill(&jac, &dcol, &mut f, &mut w, false);
                let shift = 1e-3;
                f.factor(&plan.sym, shift, 1e-14);
                let b: Vec<f64> = (0..m).map(|_| rnd()).collect();
                let mut x = vec![0.0; m];
                for i in 0..m {
                    x[plan.sym.pos[i]] = b[i];
                }
                f.solve(&plan.sym, &mut x);
                // Residual of (J D J^T + shift I) x - b with dense products.
                for i in 0..m {
                    let mut s = shift * x[plan.sym.pos[i]];
                    for k in 0..m {
                        let g: f64 = (0..n).map(|c| jd[i][c] * dcol[c] * jd[k][c]).sum();
                        s += g * x[plan.sym.pos[k]];
                    }
                    assert!((s - b[i]).abs() < 1e-9, "m={m} row {i}: {s} vs {}", b[i]);
                }
            }
        }
    }

    /// Rows `(1, t, t^2, ...)` at closely spaced `t`: n columns, rank n, and
    /// a Gram matrix whose rounding error exceeds the pivot tolerance.
    fn vandermonde(m: usize, n: usize, h: f64) -> (Vec<Vec<usize>>, Vec<Vec<f64>>) {
        let row_cols = vec![(0..n).collect::<Vec<_>>(); m];
        let vals = (0..m)
            .map(|i| {
                let t = i as f64 * h;
                (0..n).map(|k| t.powi(k as i32)).collect()
            })
            .collect();
        (row_cols, vals)
    }

    #[test]
    fn limited_factor_accepts_at_most_the_column_count() {
        for n in [3usize, 4, 5, 6] {
            for h in [1e-1, 3e-2, 1e-2, 3e-3, 1e-3] {
                let m = 3 * n;
                let (row_cols, vals) = vandermonde(m, n, h);
                let jac = rows_of(&row_cols, &vals);
                let order: Vec<usize> = (0..m).collect();
                let plan = GramPlan::new(&row_cols, n, Some(&order));
                let mut f = Factor::new(&plan.sym);
                let mut w = Vec::new();
                plan.fill(&jac, &vec![1.0; n], &mut f, &mut w, true);
                let unlimited = m - f.factor(&plan.sym, 0.0, 1e-10);
                let limited = m - f.factor_limited(&plan.sym, 0.0, 1e-10, n);
                assert!(limited <= n, "n={n} h={h}: rank {limited}");
                // Where the limit does not bind it changes nothing.
                if unlimited <= n {
                    assert_eq!(limited, unlimited, "n={n} h={h}");
                }
            }
        }
    }

    /// `b^T Z b` with the selected inverse equals the forward solve's
    /// `sum (L^-1 b)_j^2 / d_j` over accepted pivots, also with skipped
    /// (dependent) rows (mitcad#677).
    #[test]
    fn selected_inverse_matches_forward_solves() {
        let mut seed = 677u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 10_000) as f64 / 10_000.0
        };
        for &(m, n) in &[(6usize, 9usize), (40, 30), (60, 45)] {
            let mut row_cols = Vec::new();
            let mut vals = Vec::new();
            for i in 0..m {
                let mut cols = vec![i % n, (i * 7 + 3) % n, (i * 13 + 5) % n];
                cols.sort_unstable();
                cols.dedup();
                vals.push(cols.iter().map(|_| rnd() - 0.5).collect::<Vec<_>>());
                row_cols.push(cols);
            }
            // A row that repeats an earlier one: a skipped pivot.
            row_cols.push(row_cols[1].clone());
            vals.push(vals[1].clone());
            let m = m + 1;
            let jac = rows_of(&row_cols, &vals);
            for order in [None, Some((0..m).collect::<Vec<_>>())] {
                let plan = GramPlan::new(&row_cols, n, order.as_deref());
                let sym = &plan.sym;
                let mut f = Factor::new(sym);
                let mut w = Vec::new();
                plan.fill(&jac, &vec![1.0; n], &mut f, &mut w, true);
                let skipped = f.factor_limited(sym, 0.0, 1e-10, n);
                // At least the repeated row, and every row past the rank.
                assert!(skipped > m.saturating_sub(n + 1));
                let (zdiag, zx) = f.selected_inverse(sym);
                let z = |a: usize, b: usize| {
                    let (pa, pb) = (sym.pos[a], sym.pos[b]);
                    if pa == pb {
                        zdiag[pa]
                    } else {
                        sym.slot(a, b).map_or(0.0, |p| zx[p])
                    }
                };
                // The right-hand sides: one column of J each, as the
                // analysis builds them (only rows sharing a column).
                for c in 0..n {
                    let rows: Vec<(usize, f64)> = (0..m)
                        .filter_map(|i| {
                            let k = row_cols[i].iter().position(|&x| x == c)?;
                            Some((i, vals[i][k]))
                        })
                        .collect();
                    let mut b = vec![0.0; m];
                    for &(i, v) in &rows {
                        b[sym.pos[i]] = v;
                    }
                    f.forward(sym, &mut b);
                    let want: f64 = (0..m)
                        .filter(|&j| !f.skipped[j])
                        .map(|j| b[j] * b[j] / f.d[j])
                        .sum();
                    let mut got = 0.0;
                    for (k, &(i, vi)) in rows.iter().enumerate() {
                        got += vi * vi * z(i, i);
                        for &(j, vj) in &rows[..k] {
                            got += 2.0 * vi * vj * z(i, j);
                        }
                    }
                    assert!(
                        (got - want).abs() < 1e-8 * want.abs().max(1.0),
                        "m={m} column {c}: {got} vs {want}"
                    );
                }
            }
        }
    }

    /// Copies bound to a neighbour (a chain) keep the factor sparse where
    /// copies bound to one original (a star) fill it (mitcad#677).
    #[test]
    fn chained_bindings_factor_with_linear_fill() {
        // Rows `x_k - x_from(k)`, k = 1..m: unknown 0 is the original.
        let fill = |m: usize, chain: bool, order: Option<&[usize]>| {
            let row_cols: Vec<Vec<usize>> = (1..=m)
                .map(|k| vec![if chain { k - 1 } else { 0 }, k])
                .collect();
            GramPlan::new(&row_cols, m + 1, order).sym.nnz()
        };
        for m in [50usize, 200, 400] {
            let order: Vec<usize> = (0..m).collect();
            for o in [None, Some(order.as_slice())] {
                assert!(
                    fill(m, true, o) <= m,
                    "chain, {m} rows: {}",
                    fill(m, true, o)
                );
            }
            // The star's Gram matrix is dense: m (m - 1) / 2 below the
            // diagonal in any order.
            assert_eq!(fill(m, false, Some(&order)), m * (m - 1) / 2);
        }
    }
}
