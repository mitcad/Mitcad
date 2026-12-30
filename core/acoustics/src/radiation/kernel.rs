// SPDX-License-Identifier: MIT
//! The four kernels of the boundary integral equations between two points,
//! and how Burton and Miller put them together.
//!
//! `G = e^{−jkr} / 4πr`, the normals into the air. A solution outside
//! satisfies, on the surface with the speed `q = ∂p/∂n`:
//!
//! - `(−½ + M) p = L q`
//! - `N p = (½ + Mᵗ) q`
//!
//! with `L = ∫ G`, `M = ∫ ∂G/∂n_y`, `Mᵗ = ∫ ∂G/∂n_x` and `N = ∫
//! ∂²G/∂n_x∂n_y`. The first plus `α` times the second is solved,
//!
//! `(−½ + M + α N) p = (L + α (½ + Mᵗ)) q`,
//!
//! with `α = −j/k`: of the two signs the one whose system has its
//! eigenvalues in one place for waves that go out as `e^{−jkr}` (Marburg,
//! "The Burton and Miller method: Unlocking another mystery of its coupling
//! parameter", J. Comput. Acoust. 24, 2016). At low frequencies `1/k` stops
//! at the size of the box, else `N` would outweigh the rest.

use std::f64::consts::PI;

use crate::Complex;
use crate::vector::{Vector, dot};

/// The wave number and the coupling.
#[derive(Clone, Copy, Debug)]
pub(super) struct Waves {
    pub(super) k: f64,
    /// `α = −jβ`.
    pub(super) beta: f64,
}

impl Waves {
    /// For a box whose corners lie `radius` from its middle.
    pub(super) fn new(k: f64, radius: f64) -> Self {
        Self {
            k,
            beta: 1.0 / k.max(1.0 / radius),
        }
    }

    pub(super) fn alpha(&self) -> Complex {
        Complex::new(0.0, -self.beta)
    }

    /// What stands before the pressure, and before the speed, of the four
    /// integrals.
    pub(super) fn sides(&self, [l, m, mt, n]: [Complex; 4]) -> [Complex; 2] {
        [m + self.alpha() * n, l + self.alpha() * mt]
    }
}

/// `G`, `∂G/∂n_y`, `∂G/∂n_x` and `∂²G/∂n_x∂n_y` for the way `apart` from
/// the source to the point, `r` > 0.
pub(super) fn kernels(apart: Vector, nx: Vector, ny: Vector, k: f64) -> [Complex; 4] {
    let r = dot(apart, apart).sqrt();
    let inverse = 1.0 / r;
    let (sine, cosine) = (k * r).sin_cos();
    let g = Complex::new(cosine, -sine) * (inverse / (4.0 * PI));
    let of_x = dot(apart, nx) * inverse;
    let of_y = -dot(apart, ny) * inverse;
    let facing = dot(nx, ny);
    let slope = g * Complex::new(-inverse, -k);
    let square = inverse * inverse;
    let both = of_x * of_y;
    let second = Complex::new(
        (3.0 * square - k * k) * both + square * facing,
        k * inverse * (3.0 * both + facing),
    );
    [g, slope * of_y, slope * of_x, g * second]
}
