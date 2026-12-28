// SPDX-License-Identifier: MIT
//! The little stiffness a tangent is helped with while bodies are held by
//! contacts, and corrections without it where the bodies have one of their own
//! (mitcad#7034).
//!
//! A body its contacts leave free to turn has a tangent that cannot be solved.
//! A trace of the diagonal added to it ([`SHARE`]) makes it solvable. But
//! rubber's diagonal is that of its change of volume, a thousand times its
//! shear stiffness, and over the nodes of a thin arm the trace adds up to as
//! much as the arm's stiffness against bending. Newton's corrections are then
//! too short by the same share in every iteration: they reach the balance by a
//! fixed ratio, slower the softer the arm, whatever the load step.
//!
//! So the helped tangent `A` only leads the solve of the bodies' own `K = A − D`:
//! from the helped solution on, conjugate gradients with `A` as their
//! preconditioner. `K` differs from `A` in the few directions the bodies hardly
//! resist, and as many steps find them. Along a direction in which the bodies
//! have no stiffness, or a negative one, the solve ends where it is and the help
//! stays (as in truncated Newton methods: Steihaug, SIAM J. Numer. Anal. 20
//! (1983); Nocedal and Wright, "Numerical Optimization", section 7.1). It is in
//! the corrections only, never in the balance of the forces.

use crate::error::FeaError;
use crate::sparse::CsrMatrix;

/// The help, a share of the tangent's diagonal.
const SHARE: f64 = 1e-8;
/// Bodies whose own stiffness along a direction is less than this share of the
/// helped one are free in it.
const FREE: f64 = 1e-4;
/// What is left of the help is small when its correction is less than this
/// share of the whole one, by the work of the stiffness.
const SMALL: f64 = 1e-4;
/// The most steps that take it away.
const STEPS: usize = 20;

/// Solves with the helped tangent for a right-hand side.
type Helped<'a> = &'a mut dyn FnMut(&[f64]) -> Result<Vec<f64>, FeaError>;

/// A tangent with its help.
pub(crate) struct Help {
    matrix: CsrMatrix,
    added: Vec<f64>,
}

impl Help {
    /// `matrix` with its help added.
    pub(crate) fn given(mut matrix: CsrMatrix) -> Self {
        let added: Vec<f64> = matrix
            .diagonal()
            .into_iter()
            .map(|value| SHARE * value.abs())
            .collect();
        for (row, value) in added.iter().enumerate() {
            matrix.add(row, row, *value);
        }
        Self { matrix, added }
    }

    /// The helped tangent, to factorise.
    pub(crate) fn matrix(&self) -> &CsrMatrix {
        &self.matrix
    }

    /// The bodies' own `K p`.
    fn own(&self, p: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; p.len()];
        self.matrix.mul(p, &mut out);
        for ((out, added), p) in out.iter_mut().zip(&self.added).zip(p) {
            *out -= added * p;
        }
        out
    }

    /// The solution of `K x = b`, `helped` solving with the helped tangent; and
    /// the least share the bodies' own stiffness has of the helped one along
    /// the directions looked at (1 without any).
    pub(crate) fn solve(&self, b: &[f64], helped: Helped<'_>) -> Result<(Vec<f64>, f64), FeaError> {
        let dot = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
        let mut x = helped(b)?;
        let mut least = 1.0f64;
        let whole = SMALL * SMALL * dot(&x, b).abs();
        let mut r: Vec<f64> = b.iter().zip(self.own(&x)).map(|(b, k)| b - k).collect();
        let mut z = helped(&r)?;
        let mut p = z.clone();
        let mut left = dot(&r, &z);
        for _ in 0..STEPS {
            if left.is_nan() || left <= whole {
                break;
            }
            let pulled = self.own(&p);
            let own = dot(&p, &pulled);
            let with_help: f64 = own
                + p.iter()
                    .zip(&self.added)
                    .map(|(p, added)| added * p * p)
                    .sum::<f64>();
            let share = own / with_help;
            if share.is_finite() {
                least = least.min(share);
            }
            if own.is_nan() || with_help <= 0.0 || own <= FREE * with_help {
                break;
            }
            let step = left / own;
            for (x, p) in x.iter_mut().zip(&p) {
                *x += step * p;
            }
            for (r, pulled) in r.iter_mut().zip(&pulled) {
                *r -= step * pulled;
            }
            z = helped(&r)?;
            let now = dot(&r, &z);
            let turn = now / left;
            left = now;
            for (p, z) in p.iter_mut().zip(&z) {
                *p = z + turn * *p;
            }
        }
        Ok((x, least))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Arc;

    use crate::control::Control;
    use crate::solver::{SparseLdlt, SymbolicLdlt};

    const NODES: usize = 12;
    /// The help of the chain below on all its nodes together.
    const HELP: f64 = SHARE * 2e3 * NODES as f64;

    /// A chain of stiff springs, its first node on the ground with `ground`.
    fn chain(ground: f64) -> CsrMatrix {
        let rows = (0..NODES).map(|i| (i.saturating_sub(1)..(i + 2).min(NODES)).collect());
        let mut matrix = CsrMatrix::from_pattern(rows.collect());
        for i in 0..NODES - 1 {
            matrix.add(i, i, 1e3);
            matrix.add(i + 1, i + 1, 1e3);
            matrix.add(i, i + 1, -1e3);
            matrix.add(i + 1, i, -1e3);
        }
        matrix.add(0, 0, ground);
        matrix
    }

    /// The solutions with and without the help for a load on every node, and
    /// the least share met.
    fn solved(ground: f64) -> (Vec<f64>, Vec<f64>, f64) {
        let help = Help::given(chain(ground));
        let symbolic = Arc::new(SymbolicLdlt::analyse(help.matrix()).expect("analysed"));
        let control = Control::none();
        let (factor, _) =
            SparseLdlt::factor_indefinite(help.matrix(), symbolic, &control, &|row| (row, 0))
                .expect("factorised");
        let load: Vec<f64> = (0..NODES).map(|i| 1e-5 * (1.0 + i as f64)).collect();
        let mut helped = |b: &[f64]| factor.solve(b, &control);
        let with_help = helped(&load).expect("solved");
        let (own, least) = help.solve(&load, &mut helped).expect("solved");
        (with_help, own, least)
    }

    /// A chain held about as softly as the help holds it moves as its own
    /// spring lets it: the whole load over the spring at the first node.
    #[test]
    fn a_soft_body_moves_as_its_own_stiffness_lets_it() {
        let load = 1e-5 * (NODES * (NODES + 1) / 2) as f64;
        for part in [10.0, 1.0, 0.1, 0.01] {
            let ground = part * HELP;
            let (with_help, own, least) = solved(ground);
            let right = load / ground;
            assert!((own[0] / right - 1.0).abs() < 0.01, "{} {right}", own[0]);
            assert!(with_help[0] < 0.95 * right, "{} {right}", with_help[0]);
            assert!(least > 0.0 && least < 1.0, "{least}");
        }
    }

    /// A free chain, or one that is pushed off its place, keeps the help.
    #[test]
    fn a_free_body_keeps_the_help() {
        for part in [0.0, -0.5] {
            let (with_help, own, least) = solved(part * HELP);
            assert_eq!(own, with_help);
            assert!(least <= FREE, "{least}");
        }
    }
}
