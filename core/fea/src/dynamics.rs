// SPDX-License-Identifier: MIT
//! The tet10's consistent mass and geometric stiffness (mitcad#1335,
//! section 8), for modal and linear buckling analyses.
//!
//! Both are a scalar 10×10 matrix times the 3×3 identity:
//!
//! - **mass** `m_ab = ∫ ρ N_a N_b dV` (Zienkiewicz, Taylor and Zhu, "The
//!   Finite Element Method: Its Basis and Fundamentals", the consistent
//!   mass matrix);
//! - **geometric stiffness** `g_ab = ∫ ∇N_a · σ ∇N_b dV` with the Cauchy
//!   stress σ of a solved static state (Bathe, "Finite Element
//!   Procedures", section 6.2, the initial stress matrix of the updated
//!   Lagrangian formulation linearised about the reference state).
//!
//! Both integrands are of degree 4 (mass) and 3 (geometric stiffness) on a
//! straight-sided element, so they are integrated with a positive
//! 14-point rule of degree 5 (Walkington, "Quadrature on simplices of
//! arbitrary dimension", 2000), exact for straight-sided elements.

use mitcad_vec3::{self as v3, Vec3};

use crate::element::{self, geometry_at, shape};
use crate::material::Elastic;

/// The 14-point rule of degree 5 on the reference tetrahedron: points
/// (ξ, η, ζ) and weights (summing to its volume, 1/6).
pub const GAUSS14: [([f64; 3], f64); 14] = {
    const A1: f64 = 0.092_735_250_310_891_2;
    const C1: f64 = 1.0 - 3.0 * A1;
    const W1: f64 = 0.012_248_840_519_393_66;
    const A2: f64 = 0.310_885_919_263_300_6;
    const C2: f64 = 1.0 - 3.0 * A2;
    const W2: f64 = 0.018_781_320_953_002_64;
    const B: f64 = 0.454_496_295_874_350_4;
    const D: f64 = 0.5 - B;
    const W3: f64 = 0.007_091_003_462_846_911;
    [
        ([A1, A1, A1], W1),
        ([C1, A1, A1], W1),
        ([A1, C1, A1], W1),
        ([A1, A1, C1], W1),
        ([A2, A2, A2], W2),
        ([C2, A2, A2], W2),
        ([A2, C2, A2], W2),
        ([A2, A2, C2], W2),
        ([B, B, D], W3),
        ([B, D, B], W3),
        ([D, B, B], W3),
        ([D, D, B], W3),
        ([D, B, D], W3),
        ([B, D, D], W3),
    ]
};

/// The consistent mass `m_ab = ∫ ρ N_a N_b dV` of an element of
/// `density`; `None` when its Jacobian is singular. The element's mass
/// matrix is `m_ab δ_ij` (node `a`, component `i`).
pub fn mass(points: &[Vec3; 10], density: f64) -> Option<[[f64; 10]; 10]> {
    let mut m = [[0.0; 10]; 10];
    for (xi, weight) in GAUSS14 {
        let geometry = geometry_at(points, xi)?;
        let n = shape(xi);
        let factor = density * weight * geometry.det;
        for a in 0..10 {
            for b in 0..10 {
                m[a][b] += factor * n[a] * n[b];
            }
        }
    }
    Some(m)
}

/// The geometric stiffness `g_ab = ∫ ∇N_a · σ ∇N_b dV` of an element
/// whose nodes moved by `displacements` (σ from them and `elastic`);
/// `None` when its Jacobian is singular. The element's matrix is
/// `g_ab δ_ij`.
pub fn geometric_stiffness(
    points: &[Vec3; 10],
    displacements: &[Vec3; 10],
    elastic: Elastic,
) -> Option<[[f64; 10]; 10]> {
    let mut g = [[0.0; 10]; 10];
    for (xi, weight) in GAUSS14 {
        let geometry = geometry_at(points, xi)?;
        let strain = element::strain_at(points, displacements, xi)?;
        let s = element::stress_of(strain, elastic);
        // The symmetric stress as a matrix: xx, yy, zz, xy, yz, zx.
        let sigma = [[s[0], s[3], s[5]], [s[3], s[1], s[4]], [s[5], s[4], s[2]]];
        let factor = weight * geometry.det;
        let grad = &geometry.gradients;
        let mut s_grad = [[0.0; 3]; 10];
        for (out, gb) in s_grad.iter_mut().zip(grad) {
            for i in 0..3 {
                out[i] = sigma[i][0] * gb[0] + sigma[i][1] * gb[1] + sigma[i][2] * gb[2];
            }
        }
        for a in 0..10 {
            for b in 0..10 {
                let value = grad[a][0] * s_grad[b][0]
                    + grad[a][1] * s_grad[b][1]
                    + grad[a][2] * s_grad[b][2];
                g[a][b] += factor * value;
            }
        }
    }
    Some(g)
}

/// The consistent nodal forces of a body force (force per volume) given at
/// each place; exact for one that varies linearly on a straight-sided
/// element (the integrand is then of degree 3).
pub fn varying_body_force(points: &[Vec3; 10], force: impl Fn(Vec3) -> Vec3) -> Option<[Vec3; 10]> {
    let mut forces = [[0.0; 3]; 10];
    for (xi, weight) in GAUSS14 {
        let geometry = geometry_at(points, xi)?;
        let n = shape(xi);
        let place = points
            .iter()
            .zip(n)
            .fold([0.0; 3], |sum, (x, n)| v3::add_scaled(sum, *x, n));
        let f = force(place);
        for (node, value) in forces.iter_mut().zip(n) {
            *node = v3::add_scaled(*node, f, weight * geometry.det * value);
        }
    }
    Some(forces)
}

/// A scalar 10×10 matrix as the element's 30×30 one (`s_ab δ_ij`).
pub fn expand(s: &[[f64; 10]; 10]) -> [[f64; 30]; 30] {
    let mut k = [[0.0; 30]; 30];
    for a in 0..10 {
        for b in 0..10 {
            for i in 0..3 {
                k[3 * a + i][3 * b + i] = s[a][b];
            }
        }
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_tet() -> [Vec3; 10] {
        let corners = [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 3.0, 0.0],
            [0.0, 0.0, 4.0],
        ];
        let mut points = [[0.0; 3]; 10];
        points[..4].copy_from_slice(&corners);
        for (edge, [a, b]) in crate::mesh::TET10_EDGES.iter().enumerate() {
            for k in 0..3 {
                points[4 + edge][k] = 0.5 * (corners[*a][k] + corners[*b][k]);
            }
        }
        points
    }

    /// The rule integrates every monomial up to degree 5 exactly.
    #[test]
    fn rule_is_exact_to_degree_five() {
        let factorial = |n: u32| (1..=n).map(f64::from).product::<f64>();
        for i in 0..=5u32 {
            for j in 0..=5 - i {
                for k in 0..=5 - i - j {
                    let exact =
                        factorial(i) * factorial(j) * factorial(k) / factorial(i + j + k + 3);
                    let sum: f64 = GAUSS14
                        .iter()
                        .map(|(p, w)| {
                            w * p[0].powi(i as i32) * p[1].powi(j as i32) * p[2].powi(k as i32)
                        })
                        .sum();
                    assert!((sum - exact).abs() <= 1e-14 * exact, "x^{i} y^{j} z^{k}");
                }
            }
        }
    }

    /// The mass matrix' entries sum to the element's mass, and a rigid
    /// translation's kinetic energy is its mass times the speed squared.
    #[test]
    fn mass_sums_to_the_element_mass() {
        let points = unit_tet();
        let volume = 2.0 * 3.0 * 4.0 / 6.0;
        let m = mass(&points, 7.5).expect("valid");
        let total: f64 = m.iter().flatten().sum();
        assert!((total - 7.5 * volume).abs() < 1e-12 * total);
        // Symmetric and the diagonal positive.
        for a in 0..10 {
            assert!(m[a][a] > 0.0);
            for b in 0..10 {
                assert!((m[a][b] - m[b][a]).abs() < 1e-15 * total);
            }
        }
    }

    /// The geometric stiffness of a uniform uniaxial stress σ along X:
    /// `uᵀ G u = σ ∫ (∂u/∂x)² dV` for any displacement field u.
    #[test]
    fn geometric_stiffness_of_a_uniform_stress() {
        let points = unit_tet();
        let elastic = Elastic {
            lambda: 0.0,
            mu: 0.5,
        };
        // E = 1, ν = 0: u_x = ε x gives σ_xx = ε.
        let strain = 0.01;
        let pre = points.map(|p| [strain * p[0], 0.0, 0.0]);
        let g = geometric_stiffness(&points, &pre, elastic).expect("valid");
        // A trial field v = (0, x², 0): ∂v/∂x = 2x, so vᵀGv = σ ∫ 4x² dV.
        let v: Vec<f64> = points.iter().map(|p| p[0] * p[0]).collect();
        let mut energy = 0.0;
        for a in 0..10 {
            for b in 0..10 {
                energy += v[a] * g[a][b] * v[b];
            }
        }
        // ∫ x² dV over the tetrahedron with legs 2, 3, 4: V · a² / 10.
        let volume = 4.0;
        let expected = strain * 4.0 * volume * 4.0 / 10.0;
        assert!(
            (energy - expected).abs() < 1e-12 * expected,
            "{energy} {expected}"
        );
    }
}
