// SPDX-License-Identifier: MIT
//! The logarithmic strain of a nonlinear analysis with large displacements.
//!
//! A tensile test's curve is a true stress over a logarithmic strain. Read
//! with the Green–Lagrange strain `E` and taken as the second
//! Piola–Kirchhoff stress, a stretched bar carries `l² − 1` too much and
//! never reaches its limit load. So the material law works on the
//! logarithmic strain `ε = ½ ln C = ½ ln(1 + 2 E)` and gives the stress `T`
//! that does its work; before and after it stands geometry only (Miehe,
//! Apel and Lambrecht, "Anisotropic additive plasticity in the logarithmic
//! strain space", Comput. Methods Appl. Mech. Engrg. 191 (2002)):
//! `S = T : ∂ε/∂E` and `∂S/∂E = (∂ε/∂E)ᵀ : D : (∂ε/∂E) + T : ∂²ε/∂E²`. The
//! small strains' radial return stays as it is.
//!
//! The derivatives of the tensor function are its divided differences in
//! the principal axes (Daleckii and Krein): with `f(e) = ½ ln(1 + 2 e)`,
//! `(∂ε : A)_ij = f[e_i, e_j] A_ij` and
//! `(∂²ε : A : B)_ij = Σ_k f[e_i, e_k, e_j] (A_ik B_kj + B_ik A_kj)`.

use crate::linalg::symmetric_eigen;

/// The components' places: xx, yy, zz, xy, yz, zx.
const PLACES: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)];

type Matrix = [[f64; 3]; 3];

fn full(t: &[f64; 6]) -> Matrix {
    [[t[0], t[3], t[5]], [t[3], t[1], t[4]], [t[5], t[4], t[2]]]
}

/// The first divided difference of `½ ln(1 + 2 e)` at `a` and `b`.
fn first_difference(a: f64, b: f64) -> f64 {
    let z = 2.0 * (a - b) / (1.0 + 2.0 * b);
    let share = if z == 0.0 { 1.0 } else { z.ln_1p() / z };
    share / (1.0 + 2.0 * b)
}

/// The second divided difference at `a`, `b` and `c`, in any order: half the
/// second derivative where they are as good as one value.
fn second_difference(a: f64, b: f64, c: f64) -> f64 {
    let mut e = [a, b, c];
    e.sort_by(f64::total_cmp);
    let [low, middle, high] = e;
    let mean = 1.0 + 2.0 * (low + middle + high) / 3.0;
    if high - low < 1e-4 * mean {
        return -1.0 / (mean * mean);
    }
    (first_difference(high, middle) - first_difference(middle, low)) / (high - low)
}

/// A place's logarithmic strain with what brings its stress back.
pub(crate) struct LogStrain {
    /// The strain (tensor components).
    pub(crate) strain: [f64; 6],
    /// The principal Green–Lagrange strains.
    principal: [f64; 3],
    /// Their directions, as columns.
    axes: Matrix,
}

impl LogStrain {
    /// Of the Green–Lagrange strain `green` (tensor components); none when
    /// it is no strain of a body (a length pressed to nothing).
    pub(crate) fn of(green: &[f64; 6]) -> Option<Self> {
        let flat: Vec<f64> = full(green).iter().flatten().copied().collect();
        let (values, vectors) = symmetric_eigen(&flat, 3);
        let principal: [f64; 3] = std::array::from_fn(|i| values[i]);
        if !principal.iter().all(|e| e.is_finite() && *e > -0.5) {
            return None;
        }
        let axes: Matrix = std::array::from_fn(|a| std::array::from_fn(|i| vectors[i][a]));
        let log = principal.map(|e| 0.5 * (2.0 * e).ln_1p());
        let strain = PLACES.map(|(a, b)| {
            (0..3)
                .map(|i| log[i] * axes[a][i] * axes[b][i])
                .sum::<f64>()
        });
        Some(Self {
            strain,
            principal,
            axes,
        })
    }

    /// The second Piola–Kirchhoff stress of the law's stress `stress` and,
    /// when `tangent`, its derivative by the Green–Lagrange strain
    /// (engineering components) from the law's own `d`.
    pub(crate) fn pull_back(
        &self,
        stress: &[f64; 6],
        d: &[[f64; 6]; 6],
        tangent: bool,
    ) -> ([f64; 6], [[f64; 6]; 6]) {
        let (e, q) = (&self.principal, &self.axes);
        // The unit strain of each engineering component along the principal
        // axes.
        let units: [Matrix; 6] = PLACES.map(|(a, b)| {
            std::array::from_fn(|i| {
                std::array::from_fn(|j| 0.5 * (q[a][i] * q[b][j] + q[b][i] * q[a][j]))
            })
        });
        let t = full(stress);
        let along: Matrix = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                (0..3)
                    .map(|a| (0..3).map(|b| q[a][i] * t[a][b] * q[b][j]).sum::<f64>())
                    .sum()
            })
        });
        let first: Matrix =
            std::array::from_fn(|i| std::array::from_fn(|j| first_difference(e[i], e[j])));
        let pulled = std::array::from_fn(|k| {
            (0..3)
                .map(|i| {
                    (0..3)
                        .map(|j| along[i][j] * first[i][j] * units[k][i][j])
                        .sum::<f64>()
                })
                .sum()
        });
        let mut out = [[0.0; 6]; 6];
        if !tangent {
            return (pulled, out);
        }
        // Each unit strain's logarithmic strain (engineering components).
        let steps: [[f64; 6]; 6] = std::array::from_fn(|k| {
            std::array::from_fn(|c| {
                let (a, b) = PLACES[c];
                let sum: f64 = (0..3)
                    .map(|i| {
                        (0..3)
                            .map(|j| q[a][i] * first[i][j] * units[k][i][j] * q[b][j])
                            .sum::<f64>()
                    })
                    .sum();
                if c < 3 { sum } else { 2.0 * sum }
            })
        });
        // The stress times the second divided differences, by i, k, j.
        let mut second = [[[0.0; 3]; 3]; 3];
        for i in 0..3 {
            for k in 0..3 {
                for j in 0..3 {
                    second[i][k][j] = along[i][j] * second_difference(e[i], e[k], e[j]);
                }
            }
        }
        for row in 0..6 {
            let pushed: [f64; 6] =
                std::array::from_fn(|c| (0..6).map(|b| d[c][b] * steps[row][b]).sum());
            for column in 0..=row {
                let mut value: f64 = steps[column].iter().zip(&pushed).map(|(a, b)| a * b).sum();
                let (u, v) = (&units[row], &units[column]);
                for i in 0..3 {
                    for k in 0..3 {
                        for j in 0..3 {
                            value += second[i][k][j] * (u[i][k] * v[k][j] + v[i][k] * u[k][j]);
                        }
                    }
                }
                out[row][column] = value;
                out[column][row] = value;
            }
        }
        (pulled, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Elastic;
    use crate::plasticity;

    const STEEL: Elastic = Elastic {
        lambda: 115_384.615_384_615_4,
        mu: 76_923.076_923_076_92,
    };

    /// The elastic law's energy of a Green–Lagrange strain.
    fn energy(green: &[f64; 6]) -> f64 {
        let log = LogStrain::of(green).expect("a strain").strain;
        let trace = log[0] + log[1] + log[2];
        let square: f64 = log
            .iter()
            .enumerate()
            .map(|(k, v)| if k < 3 { v * v } else { 2.0 * v * v })
            .sum();
        0.5 * STEEL.lambda * trace * trace + STEEL.mu * square
    }

    fn pulled(green: &[f64; 6]) -> ([f64; 6], [[f64; 6]; 6]) {
        let log = LogStrain::of(green).expect("a strain");
        let law = plasticity::update(STEEL, None, log.strain, &Default::default());
        log.pull_back(&law.stress, &law.tangent, true)
    }

    /// The stress is the energy's derivative and the tangent the stress',
    /// also where two or three principal strains are one.
    #[test]
    fn stress_and_tangent_are_the_derivatives() {
        for green in [
            [0.05, -0.02, 0.01, 0.03, -0.01, 0.02],
            [0.04, 0.04, -0.03, 0.0, 0.0, 0.0],
            [0.02, 0.02, 0.02, 0.0, 0.0, 0.0],
            [1e-4, -3e-5, -3e-5, 2e-5, 0.0, 1e-5],
        ] {
            let (stress, tangent) = pulled(&green);
            for c in 0..6 {
                // Engineering component c: a tensor shear moves by half.
                let h = 1e-6;
                let step = if c < 3 { h } else { 0.5 * h };
                let (mut plus, mut minus) = (green, green);
                plus[c] += step;
                minus[c] -= step;
                let slope = (energy(&plus) - energy(&minus)) / (2.0 * h);
                assert!(
                    (slope - stress[c]).abs() < 1e-7 * STEEL.mu,
                    "{green:?}, component {c}: {slope} {}",
                    stress[c]
                );
                let (up, down) = (pulled(&plus).0, pulled(&minus).0);
                for row in 0..6 {
                    let slope = (up[row] - down[row]) / (2.0 * h);
                    assert!(
                        (slope - tangent[row][c]).abs() < 1e-5 * STEEL.mu,
                        "{green:?}, {row} {c}: {slope} {}",
                        tangent[row][c]
                    );
                }
            }
        }
    }

    #[test]
    fn a_stretch_gives_its_logarithm() {
        let stretch = 1.2f64;
        let green = [0.5 * (stretch * stretch - 1.0), 0.0, 0.0, 0.0, 0.0, 0.0];
        let log = LogStrain::of(&green).expect("a strain").strain;
        assert!((log[0] - stretch.ln()).abs() < 1e-14, "{log:?}");
        assert!(log[1..].iter().all(|v| v.abs() < 1e-15), "{log:?}");
        assert!(LogStrain::of(&[-0.5, 0.0, 0.0, 0.0, 0.0, 0.0]).is_none());
    }
}
