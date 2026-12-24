// SPDX-License-Identifier: MIT
//! The method of moving asymptotes (mitcad#4810): the update of the design
//! variables when the optimisation has constraints besides its volume (a
//! stress limit), written from Svanberg, "The method of moving asymptotes
//! — a new method for structural optimization" (1987) and his notes "MMA
//! and GCMMA — two methods for nonlinear optimization" (2007).
//!
//! The problem: minimise `f₀(x)` subject to `fᵢ(x) ≤ 0`, `0 ≤ x ≤ 1`,
//! with an elastic variable `yᵢ ≥ 0` per constraint that costs
//! `cᵢ yᵢ + ½ yᵢ²` (`cᵢ = 1000`), so that every subproblem has a solution
//! even when the constraints cannot all hold.
//!
//! Each iteration approximates every function by a convex separable one
//! about the current point, `rᵢ + Σⱼ pᵢⱼ / (Uⱼ − xⱼ) + qᵢⱼ / (xⱼ − Lⱼ)`,
//! with the moving asymptotes `L < x < U` (half the range away at first,
//! then moved out by 1.2 where a variable keeps its direction and in by
//! 0.7 where it oscillates, within 0.01 and 10 ranges of it), and solves
//! the approximated problem through its dual, a concave function of the
//! constraints' multipliers `λ ≥ 0`: for given `λ` each variable's minimum
//! is `(√P L + √Q U) / (√P + √Q)` within its bounds, and the dual is
//! maximised by Newton steps on the multipliers that are free, with its
//! exact gradient (the approximated constraints) and Hessian, projected
//! onto `λ ≥ 0` and halved until the dual rises.

/// The cost of an elastic variable: large, so that the constraints hold
/// wherever they can.
const ELASTIC_COST: f64 = 1000.0;
/// The asymptotes' first distance from the point, in ranges.
const ASYMPTOTE_START: f64 = 0.5;
/// How the asymptotes move out where a variable keeps its direction, and
/// in where it oscillates.
const ASYMPTOTE_OUT: f64 = 1.2;
const ASYMPTOTE_IN: f64 = 0.7;
/// The bounds of a variable's subproblem keep a tenth of the way to its
/// asymptotes free.
const ALBEFA: f64 = 0.1;
/// Keeps the approximations strictly convex.
const RAA0: f64 = 1e-5;

/// The method's state between iterations.
#[derive(Clone, Debug)]
pub struct Mma {
    /// The two points before the current one.
    previous: Option<Vec<f64>>,
    before_previous: Option<Vec<f64>>,
    low: Vec<f64>,
    upp: Vec<f64>,
    /// The last multipliers, the next dual's start.
    multipliers: Vec<f64>,
}

/// A function's value and its derivatives at the current point.
pub struct Function<'a> {
    pub value: f64,
    pub gradient: &'a [f64],
}

impl Mma {
    /// The state for `n` variables and `m` constraints.
    pub fn new(n: usize, m: usize) -> Self {
        Self {
            previous: None,
            before_previous: None,
            low: vec![0.0; n],
            upp: vec![1.0; n],
            multipliers: vec![1.0; m],
        }
    }

    /// The constraints' multipliers of the last update.
    pub fn multipliers(&self) -> &[f64] {
        &self.multipliers
    }

    /// The next point from `x` (each variable in `[0, 1]`) with the
    /// objective and the constraints (`≤ 0`) there; no variable moves by
    /// more than `move_limit`.
    pub fn update(
        &mut self,
        x: &[f64],
        objective: &Function,
        constraints: &[Function],
        move_limit: f64,
    ) -> Vec<f64> {
        let n = x.len();
        let m = constraints.len();
        if self.multipliers.len() != m {
            self.multipliers = vec![1.0; m];
        }
        // The asymptotes (the range of every variable is 1).
        match (&self.previous, &self.before_previous) {
            (Some(x1), Some(x2)) => {
                for j in 0..n {
                    let turn = (x[j] - x1[j]) * (x1[j] - x2[j]);
                    let gamma = if turn > 0.0 {
                        ASYMPTOTE_OUT
                    } else if turn < 0.0 {
                        ASYMPTOTE_IN
                    } else {
                        1.0
                    };
                    let low = x[j] - gamma * (x1[j] - self.low[j]);
                    let upp = x[j] + gamma * (self.upp[j] - x1[j]);
                    self.low[j] = low.clamp(x[j] - 10.0, x[j] - 0.01);
                    self.upp[j] = upp.clamp(x[j] + 0.01, x[j] + 10.0);
                }
            }
            _ => {
                for j in 0..n {
                    self.low[j] = x[j] - ASYMPTOTE_START;
                    self.upp[j] = x[j] + ASYMPTOTE_START;
                }
            }
        }
        // The subproblem's bounds.
        let alpha: Vec<f64> = (0..n)
            .map(|j| {
                (self.low[j] + ALBEFA * (x[j] - self.low[j]))
                    .max(x[j] - move_limit)
                    .max(0.0)
            })
            .collect();
        let beta: Vec<f64> = (0..n)
            .map(|j| {
                (self.upp[j] - ALBEFA * (self.upp[j] - x[j]))
                    .min(x[j] + move_limit)
                    .min(1.0)
            })
            .collect();
        // The approximations' coefficients.
        let coefficients = |gradient: &[f64]| -> (Vec<f64>, Vec<f64>) {
            let mut p = Vec::with_capacity(n);
            let mut q = Vec::with_capacity(n);
            for j in 0..n {
                let g = gradient[j];
                let (up, down) = (self.upp[j] - x[j], x[j] - self.low[j]);
                p.push(up * up * (1.001 * g.max(0.0) + 0.001 * (-g).max(0.0) + RAA0));
                q.push(down * down * (0.001 * g.max(0.0) + 1.001 * (-g).max(0.0) + RAA0));
            }
            (p, q)
        };
        let (p0, q0) = coefficients(objective.gradient);
        let mut p = Vec::with_capacity(m);
        let mut q = Vec::with_capacity(m);
        let mut r = Vec::with_capacity(m);
        for constraint in constraints {
            let (pi, qi) = coefficients(constraint.gradient);
            let at: f64 = (0..n)
                .map(|j| pi[j] / (self.upp[j] - x[j]) + qi[j] / (x[j] - self.low[j]))
                .sum();
            r.push(constraint.value - at);
            p.push(pi);
            q.push(qi);
        }
        let sub = Subproblem {
            low: &self.low,
            upp: &self.upp,
            alpha: &alpha,
            beta: &beta,
            p0: &p0,
            q0: &q0,
            p: &p,
            q: &q,
            r: &r,
        };
        let start: Vec<f64> = self.multipliers.iter().map(|v| v.max(0.0)).collect();
        let lambda = sub.solve_dual(start);
        let next = sub.point(&lambda);
        self.multipliers = lambda;
        self.before_previous = self.previous.take();
        self.previous = Some(x.to_vec());
        next
    }
}

/// One iteration's approximated problem.
struct Subproblem<'a> {
    low: &'a [f64],
    upp: &'a [f64],
    alpha: &'a [f64],
    beta: &'a [f64],
    p0: &'a [f64],
    q0: &'a [f64],
    p: &'a [Vec<f64>],
    q: &'a [Vec<f64>],
    r: &'a [f64],
}

impl Subproblem<'_> {
    fn variables(&self) -> usize {
        self.p0.len()
    }

    /// The variables' minimum for the multipliers `lambda`.
    fn point(&self, lambda: &[f64]) -> Vec<f64> {
        (0..self.variables())
            .map(|j| {
                let (pj, qj) = self.weights(lambda, j);
                let (sp, sq) = (pj.sqrt(), qj.sqrt());
                let x = (sp * self.low[j] + sq * self.upp[j]) / (sp + sq);
                x.clamp(self.alpha[j], self.beta[j])
            })
            .collect()
    }

    /// `P` and `Q` of variable `j` with the multipliers.
    fn weights(&self, lambda: &[f64], j: usize) -> (f64, f64) {
        let mut pj = self.p0[j];
        let mut qj = self.q0[j];
        for (i, l) in lambda.iter().enumerate() {
            pj += l * self.p[i][j];
            qj += l * self.q[i][j];
        }
        (pj, qj)
    }

    /// The dual's value, gradient and Hessian at `lambda`.
    fn dual(&self, lambda: &[f64]) -> (f64, Vec<f64>, Vec<Vec<f64>>) {
        let m = lambda.len();
        let x = self.point(lambda);
        let mut value = 0.0;
        let mut gradient: Vec<f64> = self.r.to_vec();
        let mut hessian = vec![vec![0.0; m]; m];
        let mut slopes = vec![0.0; m];
        for (j, &xj) in x.iter().enumerate() {
            let (up, down) = (self.upp[j] - xj, xj - self.low[j]);
            let (pj, qj) = self.weights(lambda, j);
            value += pj / up + qj / down;
            for i in 0..m {
                gradient[i] += self.p[i][j] / up + self.q[i][j] / down;
            }
            // A variable inside its bounds moves with the multipliers.
            let free = xj > self.alpha[j] && xj < self.beta[j];
            if free {
                let curvature = 2.0 * pj / (up * up * up) + 2.0 * qj / (down * down * down);
                for (i, slope) in slopes.iter_mut().enumerate() {
                    *slope = self.p[i][j] / (up * up) - self.q[i][j] / (down * down);
                }
                for a in 0..m {
                    for b in 0..m {
                        hessian[a][b] -= slopes[a] * slopes[b] / curvature;
                    }
                }
            }
        }
        for i in 0..m {
            value += lambda[i] * self.r[i];
            // The elastic variable: y = max(0, λ − c).
            let y = (lambda[i] - ELASTIC_COST).max(0.0);
            value += ELASTIC_COST * y + 0.5 * y * y - lambda[i] * y;
            gradient[i] -= y;
            if y > 0.0 {
                hessian[i][i] -= 1.0;
            }
        }
        (value, gradient, hessian)
    }

    /// The multipliers that maximise the dual, from `lambda`.
    fn solve_dual(&self, mut lambda: Vec<f64>) -> Vec<f64> {
        let m = lambda.len();
        if m == 0 {
            return lambda;
        }
        let (mut value, mut gradient, mut hessian) = self.dual(&lambda);
        for _ in 0..100 {
            // A multiplier at 0 whose constraint holds stays there.
            let free: Vec<usize> = (0..m)
                .filter(|&i| lambda[i] > 0.0 || gradient[i] > 0.0)
                .collect();
            let size = free
                .iter()
                .map(|&i| gradient[i].abs() * (1.0 + lambda[i]))
                .fold(0.0, f64::max);
            if free.is_empty() || size < 1e-12 {
                break;
            }
            // Newton's step on the free multipliers: −H Δ = g.
            let scale = free
                .iter()
                .map(|&i| hessian[i][i].abs())
                .fold(0.0, f64::max)
                .max(1e-12);
            let matrix: Vec<Vec<f64>> = free
                .iter()
                .map(|&a| {
                    free.iter()
                        .map(|&b| -hessian[a][b] + if a == b { 1e-10 * scale } else { 0.0 })
                        .collect()
                })
                .collect();
            let rhs: Vec<f64> = free.iter().map(|&i| gradient[i]).collect();
            let step = solve_small(matrix, rhs).unwrap_or_else(|| {
                free.iter()
                    .map(|&i| gradient[i] / hessian[i][i].abs().max(1e-12))
                    .collect()
            });
            // Where the dual is flat (every variable at a bound) the step is
            // unbounded: no longer than the elastic variables' cost, beyond
            // which the dual falls.
            let step: Vec<f64> = step
                .iter()
                .zip(&free)
                .map(|(s, &i)| {
                    let cap = 2.0 * ELASTIC_COST + lambda[i];
                    s.clamp(-cap, cap)
                })
                .collect();
            // Halved until the dual rises.
            let mut t = 1.0;
            let mut moved = false;
            for _ in 0..60 {
                let mut trial = lambda.clone();
                for (k, &i) in free.iter().enumerate() {
                    trial[i] = (lambda[i] + t * step[k]).max(0.0);
                }
                let (v, g, h) = self.dual(&trial);
                if v > value {
                    let change = trial
                        .iter()
                        .zip(&lambda)
                        .map(|(a, b)| (a - b).abs() / (1.0 + b.abs()))
                        .fold(0.0, f64::max);
                    lambda = trial;
                    (value, gradient, hessian) = (v, g, h);
                    moved = change > 1e-14;
                    break;
                }
                t *= 0.5;
            }
            if !moved {
                break;
            }
        }
        lambda
    }
}

/// `A x = b` for a small dense matrix, by Gaussian elimination with
/// partial pivoting; none when it is singular.
fn solve_small(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let factor = a[row][col] / a[col][col];
            for k in col..n {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let sum: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - sum) / a[row][row];
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Svanberg's first test problem in spirit: a convex objective with a
    /// linear constraint whose optimum lies on it. Minimise
    /// `Σ (xⱼ − 0.9)²` subject to `Σ xⱼ ≤ 1` on `[0, 1]`: every `xⱼ`
    /// is `1 / n`.
    #[test]
    fn a_constrained_quadratic_reaches_its_optimum() {
        let n = 4;
        let mut mma = Mma::new(n, 1);
        let mut x = vec![0.5; n];
        for _ in 0..80 {
            let gradient: Vec<f64> = x.iter().map(|v| 2.0 * (v - 0.9)).collect();
            let value: f64 = x.iter().map(|v| (v - 0.9) * (v - 0.9)).sum();
            let ones = vec![1.0; n];
            let constraint = x.iter().sum::<f64>() - 1.0;
            x = mma.update(
                &x,
                &Function {
                    value,
                    gradient: &gradient,
                },
                &[Function {
                    value: constraint,
                    gradient: &ones,
                }],
                0.2,
            );
        }
        for v in &x {
            assert!((v - 0.25).abs() < 1e-4, "{x:?}");
        }
        // The multiplier of the active constraint: 2 (0.9 − 0.25).
        assert!(
            (mma.multipliers()[0] - 1.3).abs() < 1e-2,
            "{:?}",
            mma.multipliers()
        );
    }

    /// Two constraints, one active and one not: minimise `−x₀ − x₁`
    /// subject to `x₀ + 2 x₁ ≤ 1` and `x₀ ≤ 2`.
    #[test]
    fn an_inactive_constraint_keeps_a_zero_multiplier() {
        let mut mma = Mma::new(2, 2);
        let mut x = vec![0.1, 0.1];
        for _ in 0..200 {
            x = mma.update(
                &x,
                &Function {
                    value: -x[0] - x[1],
                    gradient: &[-1.0, -1.0],
                },
                &[
                    Function {
                        value: x[0] + 2.0 * x[1] - 1.0,
                        gradient: &[1.0, 2.0],
                    },
                    Function {
                        value: x[0] - 2.0,
                        gradient: &[1.0, 0.0],
                    },
                ],
                0.2,
            );
        }
        // x₀ at its bound 1, x₁ = 0 on the first constraint.
        assert!((x[0] - 1.0).abs() < 1e-3 && x[1].abs() < 1e-3, "{x:?}");
        assert!(x[0] + 2.0 * x[1] <= 1.0 + 1e-3);
        assert!(mma.multipliers()[1].abs() < 1e-6, "{:?}", mma.multipliers());
    }

    #[test]
    fn small_systems_are_solved() {
        let x = solve_small(vec![vec![2.0, 1.0], vec![1.0, 3.0]], vec![3.0, 5.0]).unwrap();
        assert!((x[0] - 0.8).abs() < 1e-12 && (x[1] - 1.4).abs() < 1e-12);
        assert!(solve_small(vec![vec![0.0]], vec![1.0]).is_none());
    }
}
