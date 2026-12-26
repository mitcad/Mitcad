// SPDX-License-Identifier: MIT
//! The contact analysis' linear systems solved with one factorisation
//! (mitcad#6543). In a small-displacement analysis the bodies' stiffness
//! never changes: from one Newton iteration, load step and load case to
//! the next only the contact points' and the bolt connectors' few rows do.
//! So one matrix is factorised, the reference, the bodies with every
//! contact point sticking, and each iteration's system is solved exactly
//! from it by the Sherman–Morrison–Woodbury identity (Golub and Van Loan,
//! "Matrix Computations", section 2.1.4).
//!
//! With `B` the rows (`v = B x`: each contact point's relative
//! displacement along X, Y and Z, each connector's elongation), a system is
//!
//! `K x = f + Bᵀ (h − T (B x + d))`,
//!
//! `K` the bodies, `f` the external forces, `h` the rows' forces, `T` their
//! tangent (a 3 × 3 block per contact point, not symmetric for a sliding
//! one; a number per connector) and `d` the rows at `x = 0` (prescribed
//! displacements). The reference `A = K + Bᵀ D B` has a diagonal `D`.
//! `Z = A⁻¹ Bᵀ` and `S = B Z` are computed once, `y = A⁻¹ f` once per load
//! step. Then, with `g = h − T d` and `E = T − D`,
//!
//! `(I + S E) v = B y + S g`,  `x = y + Z (g − E v)`,
//!
//! a dense system of the rows whose tangent differs from the reference's
//! only: a hundred or so unknowns instead of a factorisation of the bodies.
//!
//! A connector's elongation is made of every node of its two end faces, so
//! that in the matrix it would be a dense block over all of them (36
//! million entries for a face of 2000 nodes); as a row it is a vector.
//!
//! The result is checked against the system itself. A system too near
//! singular for the rows' rounding (a body its contacts do not hold), or a
//! residual that is not small, gives none: the caller factorises that
//! iteration's own matrix, whose zero pivot is the refusal's.

use faer::linalg::solvers::{PartialPivLu, SolveCore};
use faer::{Conj, Mat, MatMut};

use crate::contact_analysis::RowsRefused;
use crate::control::{Control, Stage};
use crate::error::FeaError;
use crate::solver::SparseLdlt;
use crate::sparse::CsrMatrix;

/// A row of `B`: the equations and their coefficients (an equation may
/// come more than once).
pub(crate) type Row = Vec<(usize, f64)>;

/// The right-hand sides solved together for `Z`.
const COLUMNS: usize = 32;

/// The largest linear residual (of the forces) taken: a tenth of what the
/// Newton iterations converge to.
const RESIDUAL: f64 = 1e-9;

/// A pivot of the rows' system below this share of the largest one means
/// that the system is singular within rounding. The weak springs, a
/// millionth of the contact's stiffness, stay well above it.
const PIVOT: f64 = 1e-8;

/// A tangent this near the reference's (relative) is the reference's: the
/// difference is rounding.
const SAME: f64 = 1e-14;

/// The rows' forces of one iteration: `h − T (v + d)`.
pub(crate) struct Law {
    /// `h`, per row.
    pub force: Vec<f64>,
    /// `T`: each row's entries in its block's columns (a connector's in the
    /// first).
    pub tangent: Vec<[f64; 3]>,
}

/// A load step's external forces solved with the reference.
pub(crate) struct Loaded {
    /// `y = A⁻¹ f`.
    x: Vec<f64>,
    /// `B y`.
    motion: Vec<f64>,
}

/// The factorised reference and the rows' answers in it.
pub(crate) struct Reduction {
    factor: SparseLdlt,
    rows: Vec<Row>,
    /// The contact points: three rows each, before the connectors' one
    /// each.
    points: usize,
    /// `D`, per row.
    reference: Vec<f64>,
    /// `Z`, a column per row.
    response: Vec<f64>,
    /// `S`, by columns.
    flexibility: Vec<f64>,
    /// The rounding `S` carries: how far it is from symmetric (relative).
    rounding: f64,
}

/// The bytes `Z` and `S` need for `n` unknowns and `rows` rows.
pub(crate) fn memory(n: usize, rows: usize) -> u64 {
    8 * rows as u64 * (n as u64 + rows as u64)
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn along(row: &[(usize, f64)], x: &[f64]) -> f64 {
    row.iter().map(|(e, c)| c * x[*e]).sum()
}

/// `out += Σ value · row`.
fn scatter(rows: &[Row], values: &[f64], out: &mut [f64]) {
    for (row, value) in rows.iter().zip(values) {
        if *value != 0.0 {
            for (e, c) in row {
                out[*e] += c * value;
            }
        }
    }
}

impl Reduction {
    /// The rows' answers in the factorised reference `A = base + Bᵀ D B`.
    /// None when they do not fulfil the reference's equations (it is
    /// singular within rounding).
    pub fn new(
        base: &CsrMatrix,
        factor: SparseLdlt,
        rows: Vec<Row>,
        points: usize,
        reference: Vec<f64>,
        control: &Control,
    ) -> Result<Option<Self>, FeaError> {
        let (n, m) = (base.n, rows.len());
        let mut response = vec![0.0; n * m];
        for (column, row) in response.chunks_mut(n.max(1)).zip(&rows) {
            for (e, c) in row {
                column[*e] += c;
            }
        }
        let mut done = 0;
        for block in response.chunks_mut(n.max(1) * COLUMNS) {
            let columns = block.len() / n.max(1);
            factor.solve_columns(block, columns, control)?;
            done += columns;
            control.report(Stage::Factorisation, done as f64 / m as f64);
        }
        let mut flexibility = Vec::with_capacity(m * m);
        for column in response.chunks(n.max(1)) {
            flexibility.extend(rows.iter().map(|row| along(row, column)));
        }
        let (mut apart, mut largest) = (0.0f64, 0.0f64);
        for i in 0..m {
            for j in 0..=i {
                let (a, b) = (flexibility[i + j * m], flexibility[j + i * m]);
                apart = apart.max((a - b).abs());
                largest = largest.max(a.abs());
            }
        }
        let made = Self {
            factor,
            rows,
            points,
            reference,
            response,
            flexibility,
            rounding: apart / largest.max(f64::MIN_POSITIVE),
        };
        Ok(made.holds(base).then_some(made))
    }

    /// Whether `Z` fulfils the reference's equations: tried on one sum of
    /// its columns, of unequal weights so that they do not cancel.
    fn holds(&self, base: &CsrMatrix) -> bool {
        let weights: Vec<f64> = (0..self.rows.len())
            .map(|row| 1.0 + (row % 7) as f64 / 7.0)
            .collect();
        let mut x = vec![0.0; base.n];
        self.add_response(&weights, &mut x);
        let mut residual = vec![0.0; base.n];
        base.mul(&x, &mut residual);
        let forces: Vec<f64> = self
            .rows
            .iter()
            .zip(&self.reference)
            .map(|(row, d)| d * along(row, &x))
            .collect();
        scatter(&self.rows, &forces, &mut residual);
        let mut asked = vec![0.0; base.n];
        scatter(&self.rows, &weights, &mut asked);
        let size = norm(&asked);
        for (r, a) in residual.iter_mut().zip(&asked) {
            *r -= a;
        }
        self.rounding.is_finite() && norm(&residual) <= RESIDUAL * size
    }

    /// `x += Z values`.
    fn add_response(&self, values: &[f64], x: &mut [f64]) {
        for (column, value) in self.response.chunks(x.len().max(1)).zip(values) {
            if *value != 0.0 {
                for (x, z) in x.iter_mut().zip(column) {
                    *x += value * z;
                }
            }
        }
    }

    /// The bytes held.
    pub fn memory(&self) -> u64 {
        self.factor.memory() + 8 * (self.response.len() + self.flexibility.len()) as u64
    }

    /// A load step's external forces solved with the reference.
    pub fn load(&self, external: &[f64], control: &Control) -> Result<Loaded, FeaError> {
        let x = if external.iter().all(|f| *f == 0.0) {
            vec![0.0; external.len()]
        } else {
            self.factor.solve(external, control)?
        };
        let motion = self.rows.iter().map(|row| along(row, &x)).collect();
        Ok(Loaded { x, motion })
    }

    /// The first row and the length of `row`'s block.
    fn block(&self, row: usize) -> (usize, usize) {
        if row < 3 * self.points {
            (row / 3 * 3, 3)
        } else {
            (row, 1)
        }
    }

    /// Solves `K x = f + Bᵀ (h − T (B x + d))`: `base` is K, `external` f
    /// (`loaded` its answer), `offset` d. Refused when the system
    /// is singular within rounding, or its residual not small.
    pub fn solve(
        &self,
        base: &CsrMatrix,
        external: &[f64],
        loaded: &Loaded,
        offset: &[f64],
        law: &Law,
    ) -> Result<Vec<f64>, RowsRefused> {
        let m = self.rows.len();
        // `h − T v`.
        let forces = |v: &[f64]| -> Vec<f64> {
            (0..m)
                .map(|row| {
                    let (first, length) = self.block(row);
                    let held: f64 = (0..length)
                        .map(|k| law.tangent[row][k] * v[first + k])
                        .sum();
                    law.force[row] - held
                })
                .collect()
        };
        let g = forces(offset);
        // `E = T − D`, and the rows of the blocks where it is not zero.
        let change: Vec<[f64; 3]> = (0..m)
            .map(|row| {
                let mut entries = law.tangent[row];
                entries[row - self.block(row).0] -= self.reference[row];
                entries
            })
            .collect();
        let changed = |row: usize| {
            let (first, length) = self.block(row);
            (first..first + length)
                .any(|r| change[r].iter().any(|e| e.abs() > SAME * self.reference[r]))
        };
        let active: Vec<usize> = (0..m).filter(|row| changed(*row)).collect();
        let mut push = g.clone();
        if !active.is_empty() {
            let count = active.len();
            let mut v: Vec<f64> = active
                .iter()
                .map(|&row| {
                    let moved: f64 = (0..m)
                        .map(|other| self.flexibility[row + other * m] * g[other])
                        .sum();
                    loaded.motion[row] + moved
                })
                .collect();
            let system = Mat::<f64>::from_fn(count, count, |i, j| {
                let (row, column) = (active[i], active[j]);
                let (first, length) = self.block(column);
                let through: f64 = (first..first + length)
                    .map(|r| self.flexibility[row + r * m] * change[r][column - first])
                    .sum();
                if i == j { 1.0 + through } else { through }
            });
            let lu = PartialPivLu::new(system.as_ref());
            let pivots: Vec<f64> = (0..count).map(|k| lu.U()[(k, k)].abs()).collect();
            let largest = pivots.iter().copied().fold(0.0, f64::max);
            let smallest = pivots.iter().copied().fold(f64::INFINITY, f64::min);
            if pivots.iter().any(|pivot| !pivot.is_finite())
                || smallest <= PIVOT.max(100.0 * self.rounding) * largest
            {
                return Err(RowsRefused::Singular {
                    smallest,
                    largest,
                    rounding: self.rounding,
                });
            }
            lu.solve_in_place_with_conj(
                Conj::No,
                MatMut::from_column_major_slice_mut(&mut v, count, 1),
            );
            for (&column, v) in active.iter().zip(&v) {
                let (first, length) = self.block(column);
                let block = first..first + length;
                for (push, change) in push[block.clone()].iter_mut().zip(&change[block]) {
                    *push -= change[column - first] * v;
                }
            }
        }
        let mut x = loaded.x.clone();
        self.add_response(&push, &mut x);
        // The system itself at `x`.
        let mut product = vec![0.0; base.n];
        base.mul(&x, &mut product);
        let at: Vec<f64> = self
            .rows
            .iter()
            .zip(offset)
            .map(|(row, d)| along(row, &x) + d)
            .collect();
        let mut contact = vec![0.0; base.n];
        scatter(&self.rows, &forces(&at), &mut contact);
        let size = norm(external).max(norm(&product)).max(norm(&contact));
        let residual: Vec<f64> = external
            .iter()
            .zip(&contact)
            .zip(&product)
            .map(|((f, c), k)| f + c - k)
            .collect();
        let residual = norm(&residual);
        if residual <= RESIDUAL * size {
            Ok(x)
        } else {
            Err(RowsRefused::Residual {
                residual,
                forces: size,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::{SolverSettings, analyse_direct};
    use std::sync::Arc;

    /// A chain of `n` unit springs, its first node held to the ground when
    /// `held`.
    fn chain(n: usize, held: bool) -> CsrMatrix {
        let mut a = CsrMatrix::from_pattern(
            (0..n)
                .map(|i| (i.saturating_sub(1)..(i + 2).min(n)).collect())
                .collect(),
        );
        for i in 1..n {
            a.add(i, i, 1.0);
            a.add(i - 1, i - 1, 1.0);
            a.add(i, i - 1, -1.0);
            a.add(i - 1, i, -1.0);
        }
        if held {
            a.add(0, 0, 1.0);
        }
        a
    }

    /// One point on nodes 0, 2 and 4 (its three rows) with reference 5, and
    /// a connector from node 1 to node 5.
    fn reduction(base: &CsrMatrix) -> Reduction {
        let rows: Vec<Row> = vec![
            vec![(0, 1.0)],
            vec![(2, 1.0)],
            vec![(4, 1.0)],
            vec![(1, -1.0), (5, 1.0)],
        ];
        let mut a = base.clone();
        for e in [0, 2, 4] {
            a.add(e, e, 5.0);
        }
        let control = Control::none();
        let symbolic = analyse_direct(&a, &SolverSettings::default(), &control)
            .expect("analysed")
            .expect("direct");
        let factor =
            SparseLdlt::factor(&a, Arc::new(symbolic), &control, &|e| (e, 0)).expect("factorised");
        Reduction::new(base, factor, rows, 1, vec![5.0, 5.0, 5.0, 0.0], &control)
            .expect("made")
            .expect("fulfils its equations")
    }

    #[test]
    fn a_changed_tangent_is_solved_from_the_reference() {
        let base = chain(6, true);
        let reduction = reduction(&base);
        let external = [1.0, 0.0, -2.0, 0.0, 0.5, 3.0];
        let control = Control::none();
        let loaded = reduction.load(&external, &control).expect("solved");
        // An unsymmetric tangent, a connector of stiffness 7, forces and
        // offsets of their own: `solve` checks the system's residual, here
        // it is computed again from the entries.
        let law = Law {
            force: vec![0.3, -0.2, 0.1, 0.4],
            tangent: vec![
                [2.0, 0.5, 0.0],
                [0.0, 0.0, 1.5],
                [0.0, 0.0, 9.0],
                [7.0, 0.0, 0.0],
            ],
        };
        let offset = [0.01, 0.02, -0.03, 0.04];
        let x = reduction
            .solve(&base, &external, &loaded, &offset, &law)
            .expect("solves");
        let v = [
            x[0] + offset[0],
            x[2] + offset[1],
            x[4] + offset[2],
            x[5] - x[1] + offset[3],
        ];
        let row = [
            0.3 - 2.0 * v[0] - 0.5 * v[1],
            -0.2 - 1.5 * v[2],
            0.1 - 9.0 * v[2],
            0.4 - 7.0 * v[3],
        ];
        let forces = [row[0], -row[3], row[1], 0.0, row[2], row[3]];
        let mut product = [0.0; 6];
        base.mul(&x, &mut product);
        for ((f, c), k) in external.iter().zip(&forces).zip(&product) {
            let residual = f + c - k;
            assert!(residual.abs() < 1e-12, "{f} + {c} - {k} is {residual}");
        }
    }

    #[test]
    fn a_system_nothing_holds_gives_no_solution() {
        // The chain held by its point only: with the point open nothing
        // holds it, whether a force pushes it along or not.
        let base = chain(6, false);
        let reduction = reduction(&base);
        let control = Control::none();
        let open = Law {
            force: vec![0.0; 4],
            tangent: vec![[0.0; 3]; 4],
        };
        for external in [
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0, 0.0, -1.0],
        ] {
            let loaded = reduction.load(&external, &control).expect("solved");
            assert!(
                reduction
                    .solve(&base, &external, &loaded, &[0.0; 4], &open)
                    .is_err()
            );
        }
    }
}
