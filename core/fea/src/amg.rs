// SPDX-License-Identifier: MIT
//! The algebraic multigrid preconditioner of the iterative solver
//! (mitcad#1335 section 6, mitcad#3283): smoothed aggregation, our own,
//! written from the method's papers (Vaněk, Mandel and Brezina, "Algebraic
//! multigrid by smoothed aggregation for second and fourth order elliptic
//! problems", Computing 56, 1996; Brezina and Vaněk on the near-null space
//! of elasticity).
//!
//! - **Near-null space:** the six rigid-body motions of each degree of
//!   freedom's node ([`NearNullSpace`]; the analysis builds them in the
//!   nodes' bases), which an elastic body's stiffness barely resists. A
//!   system given none uses the constant vector (scalar aggregation).
//! - **Aggregation** on the nodes (blocks of degrees of freedom): two
//!   blocks are strongly connected when the norm of their coupling block
//!   is at least θ = 0.08 of the geometric mean of their diagonal blocks'
//!   norms; aggregates are a node with its strong neighbours, then the
//!   rest joined to a neighbouring aggregate, then the leftovers on their
//!   own.
//! - **Tentative prolongator:** per aggregate, the near-null space's rows
//!   orthonormalised (modified Gram–Schmidt, dependent columns dropped);
//!   their coefficients are the coarse level's near-null space.
//! - **Smoothing:** `P = (I − ω D⁻¹ A) P_tent`, `ω = 4 / (3 ρ(D⁻¹ A))` with
//!   ρ estimated by power iterations; the coarse matrix `Pᵀ A P`.
//! - **Cycle:** a V-cycle with one forward Gauss–Seidel sweep before and
//!   one backward sweep after the coarse correction (a symmetric
//!   preconditioner, as conjugate gradients need), and a dense Cholesky
//!   factor on the coarsest level.
//!
//! The GPU backend (mitcad#3282, the module `gpu`) copies the hierarchy to
//! the device and smooths with Chebyshev polynomials of `D⁻¹ A` instead of
//! Gauss–Seidel sweeps, which run one row after another; it reads the
//! levels through the crate-wide accessors below.

// The accessors and bounds only the GPU backend reads.
#![cfg_attr(not(feature = "gpu"), allow(dead_code))]

use crate::control::Control;
use crate::error::FeaError;
use crate::sparse::CsrMatrix;

/// The near-null space of a system: per block of degrees of freedom (a
/// node's free components) where it starts, and per degree of freedom its
/// value in each of `count` modes.
#[derive(Clone, Debug, PartialEq)]
pub struct NearNullSpace {
    /// The first degree of freedom of each block, then the count of
    /// degrees of freedom (`blocks + 1` entries, ascending).
    pub block_start: Vec<usize>,
    /// The modes per degree of freedom, row by row (`count` values each).
    pub modes: Vec<f64>,
    /// How many modes.
    pub count: usize,
}

impl NearNullSpace {
    /// The constant vector over blocks of one degree of freedom.
    pub fn scalar(n: usize) -> Self {
        Self {
            block_start: (0..=n).collect(),
            modes: vec![1.0; n],
            count: 1,
        }
    }
}

/// The strength of connection below which blocks are not aggregated
/// together.
const STRENGTH: f64 = 0.08;
/// A level this small is solved directly.
const COARSE_SIZE: usize = 800;
/// The most levels.
const MAX_LEVELS: usize = 16;
/// The coarsest level is factorised when it has at most this many rows
/// (else, when coarsening stalls above it, smoothed by sweeps).
const DENSE_LIMIT: usize = 3000;
/// Symmetric Gauss–Seidel sweeps on a coarsest level too large to factor.
const COARSE_SWEEPS: usize = 10;

/// A rectangular sparse matrix in compressed rows (read by the GPU
/// backend, which copies the hierarchy to the device).
#[derive(Clone, Debug, Default)]
pub(crate) struct Rect {
    pub(crate) rows: usize,
    pub(crate) cols: usize,
    pub(crate) start: Vec<usize>,
    pub(crate) index: Vec<usize>,
    pub(crate) value: Vec<f64>,
}

impl Rect {
    fn from_csr(a: &CsrMatrix) -> Self {
        Self {
            rows: a.n,
            cols: a.n,
            start: a.row_start.clone(),
            index: a.cols.clone(),
            value: a.vals.clone(),
        }
    }

    pub(crate) fn nnz(&self) -> usize {
        self.index.len()
    }

    fn row(&self, row: usize) -> (&[usize], &[f64]) {
        let range = self.start[row]..self.start[row + 1];
        (&self.index[range.clone()], &self.value[range])
    }

    /// `y = A x`.
    fn mul(&self, x: &[f64], y: &mut [f64]) {
        for (row, out) in y.iter_mut().enumerate() {
            let (cols, values) = self.row(row);
            *out = cols.iter().zip(values).map(|(c, v)| v * x[*c]).sum();
        }
    }

    /// `y += A x`.
    fn mul_add(&self, x: &[f64], y: &mut [f64]) {
        for (row, out) in y.iter_mut().enumerate() {
            let (cols, values) = self.row(row);
            *out += cols.iter().zip(values).map(|(c, v)| v * x[*c]).sum::<f64>();
        }
    }

    fn transpose(&self) -> Rect {
        let mut counts = vec![0usize; self.cols + 1];
        for &col in &self.index {
            counts[col + 1] += 1;
        }
        for k in 0..self.cols {
            counts[k + 1] += counts[k];
        }
        let start = counts.clone();
        let mut next = counts;
        let mut index = vec![0; self.nnz()];
        let mut value = vec![0.0; self.nnz()];
        for row in 0..self.rows {
            let (cols, values) = self.row(row);
            for (col, v) in cols.iter().zip(values) {
                let at = next[*col];
                index[at] = row;
                value[at] = *v;
                next[*col] += 1;
            }
        }
        Rect {
            rows: self.cols,
            cols: self.rows,
            start,
            index,
            value,
        }
    }

    /// `self · other` (rows in ascending column order).
    fn matmul(&self, other: &Rect, control: &Control) -> Result<Rect, FeaError> {
        let mut accumulator = vec![0.0; other.cols];
        let mut seen = vec![usize::MAX; other.cols];
        let mut touched: Vec<usize> = Vec::new();
        let mut out = Rect {
            rows: self.rows,
            cols: other.cols,
            start: Vec::with_capacity(self.rows + 1),
            ..Rect::default()
        };
        out.start.push(0);
        for row in 0..self.rows {
            if row % 4096 == 0 {
                control.check()?;
            }
            touched.clear();
            let (cols, values) = self.row(row);
            for (k, a) in cols.iter().zip(values) {
                let (other_cols, other_values) = other.row(*k);
                for (j, b) in other_cols.iter().zip(other_values) {
                    if seen[*j] != row {
                        seen[*j] = row;
                        accumulator[*j] = 0.0;
                        touched.push(*j);
                    }
                    accumulator[*j] += a * b;
                }
            }
            touched.sort_unstable();
            for &j in &touched {
                out.index.push(j);
                out.value.push(accumulator[j]);
            }
            out.start.push(out.index.len());
        }
        Ok(out)
    }

    fn diagonal(&self) -> Vec<f64> {
        (0..self.rows)
            .map(|row| {
                let (cols, values) = self.row(row);
                cols.binary_search(&row).map_or(0.0, |at| values[at])
            })
            .collect()
    }
}

/// One level of the hierarchy: its matrix, its diagonal, the prolongator
/// to it from the next coarser level and its transpose, and the bound on
/// the spectral radius of `D⁻¹ A` (the GPU backend's Chebyshev smoother
/// needs it).
pub(crate) struct Level {
    pub(crate) a: Rect,
    pub(crate) diagonal: Vec<f64>,
    pub(crate) p: Rect,
    pub(crate) r: Rect,
    pub(crate) rho: f64,
}

/// The coarsest level's dense LDLᵀ factor (rows below a tiny pivot are
/// left out: a pseudo-inverse, enough for a preconditioner).
pub(crate) struct Dense {
    pub(crate) n: usize,
    /// Row-major; the strictly lower triangle is the unit factor L (the
    /// rest is left over from the matrix and not read).
    pub(crate) l: Vec<f64>,
    /// The pivots, zero where left out.
    pub(crate) d: Vec<f64>,
}

impl Dense {
    fn factor(a: &Rect) -> Self {
        let n = a.rows;
        let mut l = vec![0.0; n * n];
        for row in 0..n {
            let (cols, values) = a.row(row);
            for (c, v) in cols.iter().zip(values) {
                l[row * n + c] = *v;
            }
        }
        let largest = (0..n).map(|i| l[i * n + i].abs()).fold(0.0, f64::max);
        let mut d = vec![0.0; n];
        for j in 0..n {
            let mut pivot = l[j * n + j];
            for k in 0..j {
                pivot -= l[j * n + k] * l[j * n + k] * d[k];
            }
            d[j] = if pivot > 1e-13 * largest { pivot } else { 0.0 };
            for i in j + 1..n {
                let mut sum = l[i * n + j];
                for k in 0..j {
                    sum -= l[i * n + k] * l[j * n + k] * d[k];
                }
                l[i * n + j] = if d[j] != 0.0 { sum / d[j] } else { 0.0 };
            }
        }
        Self { n, l, d }
    }

    fn solve(&self, b: &[f64], x: &mut [f64]) {
        let n = self.n;
        x.copy_from_slice(b);
        for i in 0..n {
            let mut sum = x[i];
            for k in 0..i {
                sum -= self.l[i * n + k] * x[k];
            }
            x[i] = sum;
        }
        for i in 0..n {
            x[i] = if self.d[i] != 0.0 {
                x[i] / self.d[i]
            } else {
                0.0
            };
        }
        for i in (0..n).rev() {
            let mut sum = x[i];
            for k in i + 1..n {
                sum -= self.l[k * n + i] * x[k];
            }
            x[i] = sum;
        }
    }
}

/// How the coarsest level is solved.
pub(crate) enum Coarsest {
    /// Its dense factor.
    Dense(Dense),
    /// Symmetric Gauss–Seidel sweeps (a coarsest level too large to
    /// factor; its diagonal, and the bound on the spectral radius of
    /// `D⁻¹ A` for the GPU backend's Chebyshev sweeps).
    Sweeps(Vec<f64>, f64),
}

/// Sweeps on a coarsest level too large to factor (the GPU backend's
/// Chebyshev steps there are twice as many, one polynomial).
pub(crate) const COARSEST_SWEEPS: usize = COARSE_SWEEPS;

/// The smoothed aggregation hierarchy of a symmetric positive definite
/// matrix.
pub struct Amg {
    levels: Vec<Level>,
    coarse: Rect,
    coarsest: Coarsest,
}

impl Amg {
    /// Builds the hierarchy of `a` with its near-null space.
    pub fn new(a: &CsrMatrix, near: &NearNullSpace, control: &Control) -> Result<Self, FeaError> {
        let mut levels = Vec::new();
        let mut current = Rect::from_csr(a);
        let mut near = near.clone();
        while current.rows > COARSE_SIZE && levels.len() < MAX_LEVELS {
            control.check()?;
            let blocks = near.block_start.len() - 1;
            let (aggregate, count) = aggregate(&current, &near.block_start);
            // Coarsening that hardly reduces the level is not worth a level.
            if count == 0 || count * 10 > blocks * 9 {
                break;
            }
            let (tentative, coarse_near) = tentative(&aggregate, count, &near);
            if tentative.cols >= current.rows {
                break;
            }
            let diagonal = current.diagonal();
            let inverse: Vec<f64> = diagonal
                .iter()
                .map(|d| if *d > 0.0 { 1.0 / d } else { 0.0 })
                .collect();
            let rho = spectral_radius(&current, &inverse);
            let omega = if rho > 0.0 { 4.0 / (3.0 * rho) } else { 0.0 };
            let ap = current.matmul(&tentative, control)?;
            let p = smooth(&tentative, &ap, &inverse, omega);
            let r = p.transpose();
            let coarse = r.matmul(&current.matmul(&p, control)?, control)?;
            levels.push(Level {
                a: current,
                diagonal,
                p,
                r,
                rho,
            });
            current = coarse;
            near = coarse_near;
        }
        let coarsest = if current.rows <= DENSE_LIMIT {
            Coarsest::Dense(Dense::factor(&current))
        } else {
            let diagonal = current.diagonal();
            let inverse: Vec<f64> = diagonal
                .iter()
                .map(|d| if *d > 0.0 { 1.0 / d } else { 0.0 })
                .collect();
            let rho = spectral_radius(&current, &inverse);
            Coarsest::Sweeps(diagonal, rho)
        };
        Ok(Self {
            levels,
            coarse: current,
            coarsest,
        })
    }

    /// The bytes the hierarchy holds (the coarse matrices, prolongators
    /// and the dense factor).
    pub fn memory(&self) -> u64 {
        let sparse: usize = self
            .levels
            .iter()
            .map(|level| level.a.nnz() + level.p.nnz() + level.r.nnz())
            .sum::<usize>()
            + self.coarse.nnz();
        let dense = match &self.coarsest {
            Coarsest::Dense(dense) => (dense.n as u64).pow(2) * 8,
            Coarsest::Sweeps(diagonal, _) => diagonal.len() as u64 * 8,
        };
        (sparse as u64) * 16 + dense
    }

    /// The number of levels, the coarsest included.
    pub fn depth(&self) -> usize {
        self.levels.len() + 1
    }

    /// The levels above the coarsest, finest first (the GPU backend's
    /// copy).
    pub(crate) fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// The coarsest level's matrix and how it is solved.
    pub(crate) fn coarsest(&self) -> (&Rect, &Coarsest) {
        (&self.coarse, &self.coarsest)
    }

    /// `z ≈ A⁻¹ r` by one V-cycle.
    pub fn apply(&self, r: &[f64], z: &mut [f64]) {
        self.cycle(0, r, z);
    }

    fn cycle(&self, level: usize, b: &[f64], x: &mut [f64]) {
        let Some(this) = self.levels.get(level) else {
            match &self.coarsest {
                Coarsest::Dense(dense) => dense.solve(b, x),
                Coarsest::Sweeps(diagonal, _) => {
                    x.iter_mut().for_each(|v| *v = 0.0);
                    for _ in 0..COARSE_SWEEPS {
                        gauss_seidel(&self.coarse, diagonal, b, x, false);
                        gauss_seidel(&self.coarse, diagonal, b, x, true);
                    }
                }
            }
            return;
        };
        x.iter_mut().for_each(|v| *v = 0.0);
        gauss_seidel(&this.a, &this.diagonal, b, x, false);
        let mut residual = vec![0.0; b.len()];
        this.a.mul(x, &mut residual);
        for (res, b) in residual.iter_mut().zip(b) {
            *res = b - *res;
        }
        let mut coarse_b = vec![0.0; this.p.cols];
        this.r.mul(&residual, &mut coarse_b);
        let mut coarse_x = vec![0.0; this.p.cols];
        self.cycle(level + 1, &coarse_b, &mut coarse_x);
        this.p.mul_add(&coarse_x, x);
        gauss_seidel(&this.a, &this.diagonal, b, x, true);
    }
}

/// One Gauss–Seidel sweep, forward or backward.
fn gauss_seidel(a: &Rect, diagonal: &[f64], b: &[f64], x: &mut [f64], backward: bool) {
    let mut step = |row: usize| {
        let d = diagonal[row];
        if d <= 0.0 {
            return;
        }
        let (cols, values) = a.row(row);
        let mut sum = b[row];
        for (c, v) in cols.iter().zip(values) {
            if *c != row {
                sum -= v * x[*c];
            }
        }
        x[row] = sum / d;
    };
    if backward {
        (0..a.rows).rev().for_each(&mut step);
    } else {
        (0..a.rows).for_each(&mut step);
    }
}

/// The aggregate of each block and the number of aggregates.
fn aggregate(a: &Rect, block_start: &[usize]) -> (Vec<usize>, usize) {
    let blocks = block_start.len() - 1;
    let mut block_of = vec![0usize; a.rows];
    for block in 0..blocks {
        for dof in block_start[block]..block_start[block + 1] {
            block_of[dof] = block;
        }
    }
    // The blocks' coupling norms (squared, summed over their entries).
    let mut neighbours: Vec<Vec<(usize, f64)>> = Vec::with_capacity(blocks);
    let mut diagonal = vec![0.0; blocks];
    let mut sums = vec![0.0; blocks];
    let mut seen = vec![usize::MAX; blocks];
    let mut touched = Vec::new();
    for block in 0..blocks {
        touched.clear();
        for row in block_start[block]..block_start[block + 1] {
            let (cols, values) = a.row(row);
            for (c, v) in cols.iter().zip(values) {
                let other = block_of[*c];
                if seen[other] != block {
                    seen[other] = block;
                    sums[other] = 0.0;
                    touched.push(other);
                }
                sums[other] += v * v;
            }
        }
        let mut list = Vec::with_capacity(touched.len());
        for &other in &touched {
            if other == block {
                diagonal[block] = sums[other].sqrt();
            } else {
                list.push((other, sums[other].sqrt()));
            }
        }
        neighbours.push(list);
    }
    let strong: Vec<Vec<(usize, f64)>> = neighbours
        .into_iter()
        .enumerate()
        .map(|(block, list)| {
            list.into_iter()
                .filter(|(other, norm)| {
                    *norm >= STRENGTH * (diagonal[block] * diagonal[*other]).sqrt()
                })
                .collect()
        })
        .collect();
    const NONE: usize = usize::MAX;
    let mut aggregate = vec![NONE; blocks];
    let mut count = 0;
    // A block whose strong neighbours are all free starts an aggregate
    // with them.
    for block in 0..blocks {
        if aggregate[block] != NONE || strong[block].is_empty() {
            continue;
        }
        if strong[block]
            .iter()
            .all(|(other, _)| aggregate[*other] == NONE)
        {
            aggregate[block] = count;
            for (other, _) in &strong[block] {
                aggregate[*other] = count;
            }
            count += 1;
        }
    }
    // The rest join the aggregate they are most strongly connected to.
    let first_pass = aggregate.clone();
    for block in 0..blocks {
        if aggregate[block] != NONE {
            continue;
        }
        if let Some((_, target)) = strong[block]
            .iter()
            .filter(|(other, _)| first_pass[*other] != NONE)
            .map(|(other, norm)| (*norm, first_pass[*other]))
            .max_by(|a, b| a.0.total_cmp(&b.0))
        {
            aggregate[block] = target;
        }
    }
    // Leftovers: with their free strong neighbours, or alone.
    for block in 0..blocks {
        if aggregate[block] != NONE {
            continue;
        }
        aggregate[block] = count;
        for (other, _) in &strong[block] {
            if aggregate[*other] == NONE {
                aggregate[*other] = count;
            }
        }
        count += 1;
    }
    (aggregate, count)
}

/// The tentative prolongator of the aggregates and the coarse level's
/// near-null space.
fn tentative(aggregate: &[usize], count: usize, near: &NearNullSpace) -> (Rect, NearNullSpace) {
    let k = near.count;
    let rows = *near.block_start.last().unwrap_or(&0);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (block, &agg) in aggregate.iter().enumerate() {
        for dof in near.block_start[block]..near.block_start[block + 1] {
            members[agg].push(dof);
        }
    }
    // Per fine row its (coarse column, value) entries.
    let mut entries: Vec<Vec<(usize, f64)>> = vec![Vec::new(); rows];
    let mut coarse_start = vec![0usize];
    let mut coarse_modes: Vec<f64> = Vec::new();
    for dofs in &members {
        let m = dofs.len();
        if m == 0 {
            continue;
        }
        // Columns of the aggregate's near-null space, orthonormalised.
        let column =
            |j: usize| -> Vec<f64> { dofs.iter().map(|d| near.modes[d * k + j]).collect() };
        let scale = (0..k)
            .map(|j| column(j).iter().map(|v| v * v).sum::<f64>().sqrt())
            .fold(0.0, f64::max);
        let mut q: Vec<Vec<f64>> = Vec::new();
        let mut r = vec![vec![0.0; k]; k.min(m)];
        for j in 0..k {
            let mut v = column(j);
            for (i, qi) in q.iter().enumerate() {
                let along: f64 = qi.iter().zip(&v).map(|(a, b)| a * b).sum();
                r[i][j] = along;
                for (x, y) in v.iter_mut().zip(qi) {
                    *x -= along * y;
                }
            }
            let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            if norm > 1e-10 * scale && q.len() < m {
                r[q.len()][j] = norm;
                q.push(v.into_iter().map(|x| x / norm).collect());
            }
        }
        let first = *coarse_start.last().unwrap_or(&0);
        for (i, qi) in q.iter().enumerate() {
            for (local, dof) in dofs.iter().enumerate() {
                if qi[local] != 0.0 {
                    entries[*dof].push((first + i, qi[local]));
                }
            }
            coarse_modes.extend_from_slice(&r[i]);
        }
        coarse_start.push(first + q.len());
    }
    let cols = *coarse_start.last().unwrap_or(&0);
    let mut p = Rect {
        rows,
        cols,
        start: Vec::with_capacity(rows + 1),
        ..Rect::default()
    };
    p.start.push(0);
    for mut row in entries {
        row.sort_unstable_by_key(|(c, _)| *c);
        for (c, v) in row {
            p.index.push(c);
            p.value.push(v);
        }
        p.start.push(p.index.len());
    }
    (
        p,
        NearNullSpace {
            block_start: coarse_start,
            modes: coarse_modes,
            count: k,
        },
    )
}

/// `P_tent − ω D⁻¹ (A P_tent)`: the pattern of `A P_tent` holds that of
/// `P_tent` (the diagonal of `A` is not zero).
fn smooth(tentative: &Rect, ap: &Rect, inverse: &[f64], omega: f64) -> Rect {
    let mut p = Rect {
        rows: ap.rows,
        cols: ap.cols,
        start: Vec::with_capacity(ap.rows + 1),
        ..Rect::default()
    };
    p.start.push(0);
    for row in 0..ap.rows {
        let (cols, values) = ap.row(row);
        let (t_cols, t_values) = tentative.row(row);
        let mut t = 0;
        for (c, v) in cols.iter().zip(values) {
            let mut value = -omega * inverse[row] * v;
            while t < t_cols.len() && t_cols[t] < *c {
                // Not in A P_tent's pattern: kept as it is.
                p.index.push(t_cols[t]);
                p.value.push(t_values[t]);
                t += 1;
            }
            if t < t_cols.len() && t_cols[t] == *c {
                value += t_values[t];
                t += 1;
            }
            p.index.push(*c);
            p.value.push(value);
        }
        while t < t_cols.len() {
            p.index.push(t_cols[t]);
            p.value.push(t_values[t]);
            t += 1;
        }
        p.start.push(p.index.len());
    }
    p
}

/// The largest eigenvalue of `D⁻¹ A` by power iterations (a little over,
/// as smoothing needs an upper bound).
fn spectral_radius(a: &Rect, inverse: &[f64]) -> f64 {
    let n = a.rows;
    if n == 0 {
        return 0.0;
    }
    // A fixed, varied start vector (no randomness: the same every solve).
    let mut x: Vec<f64> = (0..n)
        .map(|i| 1.0 + ((i * 7919) % 97) as f64 / 97.0)
        .collect();
    let mut y = vec![0.0; n];
    let mut rho = 0.0;
    for _ in 0..15 {
        let norm = x.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm == 0.0 {
            return 0.0;
        }
        x.iter_mut().for_each(|v| *v /= norm);
        a.mul(&x, &mut y);
        for (v, d) in y.iter_mut().zip(inverse) {
            *v *= d;
        }
        rho = y.iter().map(|v| v * v).sum::<f64>().sqrt();
        std::mem::swap(&mut x, &mut y);
    }
    1.05 * rho
}
