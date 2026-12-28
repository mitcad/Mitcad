// SPDX-License-Identifier: MIT
//! The stress constraint of a topology optimisation (mitcad#1335 section
//! 13's minimum safety factor, mitcad#4810), written from Le, Norato,
//! Bruns, Ha and Tortorelli, "Stress-based topology optimization for
//! continua" (2010), and Holmberg, Torstenfelt and Klarbring, "Stress
//! constrained topology optimization" (2013):
//!
//! - **Stress of a voxel:** the von Mises stress of the solid material's
//!   strain at its eight corners, where a bent member's surface lies,
//!   scaled by `ρ^q` (`q = ½`, the relaxed stress of Le et al.: a void voxel
//!   carries none, so the constraint does not hold on to it). At its centre
//!   a member two voxels thick shows less than half of its surface stress,
//!   one of four voxels three quarters.
//! - **Bending:** the trilinear brick cannot bend, only shear and stretch
//!   (the parasitic shear; R. D. Cook, D. S. Malkus, M. E. Plesha and R. J.
//!   Witt, *Concepts and Applications of Finite Element Analysis*, 4th ed.,
//!   Wiley 2002, ch. 3), which makes it stiffer in bending than the material
//!   by the share `p = ν² / (1 − ν²) + 1 / (2 (1 + ν))`: the strain held
//!   across the member and the shear. A member `n` voxels thick therefore
//!   bends too little by `1 / (1 + p / n²)`, and the part of the stress that
//!   changes through the voxel is raised by `1 + p / 2`, exact for two voxels
//!   and within 2 % from there on ([`corner_stress_matrices`]).
//! - **Measure:** the P-norm of the design voxels' corner stresses over every
//!   load case, `σ_PN = (Σ σₑᴾ)^(1/P)`, `P = 8`; the preserved voxels are
//!   left out with their corners (they hold the supports and loads, whose
//!   points and edges have no finite stress, and the optimisation cannot
//!   change them). The
//!   optimisation scales it by the largest stress over the measure
//!   (adaptively, half the new ratio and half the last), so that the
//!   constraint `c σ_PN ≤ σ_allowed` is close to the largest stress's.
//! - **Sensitivities** by the adjoint method: one more solve per load case
//!   with the measure's derivative to the displacements as its load.

use super::hex::{HexMatrix, corner};
use super::multigrid::{Hierarchy, NodeSupports};
use super::{Role, VoxelGrid, cell_couplings, for_cells};
use crate::control::Control;
use crate::error::FeaError;

/// The relaxed stress's exponent.
pub const STRESS_EXPONENT: f64 = 0.5;
/// The P-norm's exponent.
pub const NORM_EXPONENT: f64 = 8.0;

/// The stress at a point of a voxel per unit Young's modulus: `σ = E S uₑ`
/// (Voigt order xx, yy, zz, xy, yz, zx).
pub type StressMatrix = [[f64; 24]; 6];

/// [`StressMatrix`] of a cube of side `h` with Poisson's ratio `nu` at the
/// point `at` of it (each coordinate from -1 to 1).
fn stress_matrix(h: f64, nu: f64, at: [f64; 3]) -> StressMatrix {
    let lambda = nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    let mu = 1.0 / (2.0 * (1.0 + nu));
    // dN_a/dx = s_x (1 + s_y y) (1 + s_z z) / (4 h); the strains,
    // engineering shears.
    let mut strain = [[0.0; 24]; 6];
    for a in 0..8 {
        let s = corner(a).map(|c| if c == 0 { -1.0 } else { 1.0 });
        let f: [f64; 3] = std::array::from_fn(|d| 1.0 + s[d] * at[d]);
        let d = [
            s[0] * f[1] * f[2] / (4.0 * h),
            f[0] * s[1] * f[2] / (4.0 * h),
            f[0] * f[1] * s[2] / (4.0 * h),
        ];
        let c = 3 * a;
        strain[0][c] = d[0];
        strain[1][c + 1] = d[1];
        strain[2][c + 2] = d[2];
        strain[3][c] = d[1];
        strain[3][c + 1] = d[0];
        strain[4][c + 1] = d[2];
        strain[4][c + 2] = d[1];
        strain[5][c] = d[2];
        strain[5][c + 2] = d[0];
    }
    let mut stress = [[0.0; 24]; 6];
    for col in 0..24 {
        let volumetric = lambda * (strain[0][col] + strain[1][col] + strain[2][col]);
        for row in 0..3 {
            stress[row][col] = volumetric + 2.0 * mu * strain[row][col];
        }
        for row in 3..6 {
            stress[row][col] = mu * strain[row][col];
        }
    }
    stress
}

/// The stress at a voxel's centre.
pub fn centre_stress_matrix(h: f64, nu: f64) -> StressMatrix {
    stress_matrix(h, nu, [0.0; 3])
}

/// The stress at a voxel's eight corners, in [`corner`]'s order, the part
/// that changes through the voxel raised by what the brick is too stiff in
/// bending (see the module).
pub fn corner_stress_matrices(h: f64, nu: f64) -> [StressMatrix; 8] {
    let bending = 1.0 + 0.5 * (nu * nu / (1.0 - nu * nu) + 0.5 / (1.0 + nu));
    let centre = centre_stress_matrix(h, nu);
    std::array::from_fn(|a| {
        let at = corner(a).map(|c| if c == 0 { -1.0 } else { 1.0 });
        let mut matrix = stress_matrix(h, nu, at);
        for (row, middle) in matrix.iter_mut().zip(&centre) {
            for (value, middle) in row.iter_mut().zip(middle) {
                *value = middle + bending * (*value - middle);
            }
        }
        matrix
    })
}

/// The stress `S uₑ` of a voxel's displacements.
pub(crate) fn stress_of(matrix: &StressMatrix, ue: &[f64; 24]) -> [f64; 6] {
    std::array::from_fn(|row| matrix[row].iter().zip(ue).map(|(s, u)| s * u).sum())
}

/// The nodes of the preserved voxels: a stress there is not the design's.
pub fn kept_nodes(grid: &VoxelGrid, roles: &[Role]) -> Vec<bool> {
    let mut kept = vec![false; grid.node_count()];
    for (cell, role) in roles.iter().enumerate() {
        if *role == Role::Solid {
            for node in grid.cell_nodes(grid.cell_coords(cell)) {
                kept[node] = true;
            }
        }
    }
    kept
}

/// The von Mises stress of a Voigt stress and its derivatives to it (0
/// where it is 0).
pub fn von_mises(s: &[f64; 6]) -> (f64, [f64; 6]) {
    let value = (0.5 * ((s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2))
        + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]))
        .sqrt();
    if value <= 0.0 {
        return (0.0, [0.0; 6]);
    }
    let half = 0.5 / value;
    (
        value,
        [
            half * (2.0 * s[0] - s[1] - s[2]),
            half * (2.0 * s[1] - s[2] - s[0]),
            half * (2.0 * s[2] - s[0] - s[1]),
            3.0 * s[3] / value,
            3.0 * s[4] / value,
            3.0 * s[5] / value,
        ],
    )
}

/// A design's stress measure with its derivatives.
pub struct StressMeasure {
    /// The P-norm of the design voxels' relaxed stresses.
    pub norm: f64,
    /// The largest of them.
    pub max: f64,
    /// The norm's derivatives to each voxel's physical density.
    pub d_physical: Vec<f64>,
}

/// Where a design's stresses are looked at: the corners of its design
/// voxels that are no preserved voxel's.
#[derive(Clone, Copy)]
pub struct Points<'a> {
    pub grid: &'a VoxelGrid,
    pub roles: &'a [Role],
    /// [`kept_nodes`].
    pub kept: &'a [bool],
    /// [`corner_stress_matrices`].
    pub stress: &'a [StressMatrix; 8],
    pub youngs: f64,
    pub threads: usize,
}

impl Points<'_> {
    /// The solid material's von Mises stress at each voxel's corners under
    /// the displacements `u` (0 where none is looked at).
    fn solid(&self, u: &[f64]) -> Vec<[f64; 8]> {
        for_cells(self.grid.cell_count(), self.threads, [0.0; 8], &|cell| {
            if self.roles[cell] != Role::Design {
                return [0.0; 8];
            }
            let (nodes, ue) = gather(self.grid, u, cell);
            std::array::from_fn(|a| {
                if self.kept[nodes[a]] {
                    0.0
                } else {
                    self.youngs * von_mises(&stress_of(&self.stress[a], &ue)).0
                }
            })
        })
    }
}

/// A voxel's nodes and its displacements.
pub(crate) fn gather(grid: &VoxelGrid, u: &[f64], cell: usize) -> ([usize; 8], [f64; 24]) {
    let nodes = grid.cell_nodes(grid.cell_coords(cell));
    let mut ue = [0.0; 24];
    for (a, &n) in nodes.iter().enumerate() {
        ue[3 * a..3 * a + 3].copy_from_slice(&u[3 * n..3 * n + 3]);
    }
    (nodes, ue)
}

/// The relaxed stress's factor `ρ^q`.
pub(super) fn relaxed(rho: f64) -> f64 {
    rho.clamp(1e-9, 1.0).powf(STRESS_EXPONENT)
}

/// What the measure takes of the analysis besides the displacements.
pub struct Analysis<'a> {
    pub points: Points<'a>,
    /// The reference voxel's stiffness matrix (modulus 1).
    pub k0: &'a HexMatrix,
    pub void_youngs: f64,
    pub penalty: f64,
    pub hierarchy: &'a Hierarchy<'a>,
    pub supports: &'a NodeSupports,
    pub tolerance: f64,
}

/// A stress this small a share of the measure weighs nothing in it: its
/// seventh power is under 1e-14.
pub(super) const NEGLIGIBLE: f64 = 0.01;

/// The stress measure of the physical densities `physical` with each load
/// case's displacements, and its sensitivities (one adjoint solve per
/// case, started from `adjoints`, which keep the solutions).
pub fn measure(
    analysis: &Analysis,
    physical: &[f64],
    displacements: &[Vec<f64>],
    adjoints: &mut [Vec<f64>],
    control: &Control,
) -> Result<StressMeasure, FeaError> {
    let points = &analysis.points;
    let grid = points.grid;
    let count = grid.cell_count();
    let solid: Vec<Vec<[f64; 8]>> = displacements.iter().map(|u| points.solid(u)).collect();
    let largest = |stresses: &[f64; 8]| stresses.iter().copied().fold(0.0, f64::max);
    let mut max: f64 = 0.0;
    for case in &solid {
        for (stresses, &rho) in case.iter().zip(physical) {
            max = max.max(relaxed(rho) * largest(stresses));
        }
    }
    if max <= 0.0 {
        return Ok(StressMeasure {
            norm: 0.0,
            max: 0.0,
            d_physical: vec![0.0; count],
        });
    }
    control.check()?;
    let p = NORM_EXPONENT;
    let mut sum = 0.0;
    for case in &solid {
        for (stresses, &rho) in case.iter().zip(physical) {
            let scale = relaxed(rho) / max;
            sum += stresses.iter().map(|s| (scale * s).powf(p)).sum::<f64>();
        }
    }
    let norm = max * sum.powf(1.0 / p);
    let mut d_physical = vec![0.0; count];
    for ((case, u), adjoint) in solid.iter().zip(displacements).zip(adjoints.iter_mut()) {
        // The adjoint load: ∂σ_PN/∂u.
        let mut load = vec![0.0; u.len()];
        for (cell, stresses) in case.iter().enumerate() {
            let rho = physical[cell].clamp(1e-9, 1.0);
            let factor = relaxed(rho);
            if factor * largest(stresses) < NEGLIGIBLE * norm {
                continue;
            }
            let (nodes, ue) = gather(grid, u, cell);
            for (a, &value) in stresses.iter().enumerate() {
                let sigma = factor * value;
                if sigma < NEGLIGIBLE * norm {
                    continue;
                }
                // ∂σ_PN/∂σₑ.
                let weight = (sigma / norm).powf(p - 1.0);
                // Explicit: through ρ^q.
                d_physical[cell] +=
                    weight * STRESS_EXPONENT * rho.powf(STRESS_EXPONENT - 1.0) * value;
                let matrix = &points.stress[a];
                let (_, gradient) = von_mises(&stress_of(matrix, &ue));
                let scale = weight * factor * points.youngs;
                for (b, &n) in nodes.iter().enumerate() {
                    for c in 0..3 {
                        let along: f64 = (0..6)
                            .map(|row| matrix[row][3 * b + c] * gradient[row])
                            .sum();
                        load[3 * n + c] += scale * along;
                    }
                }
            }
        }
        analysis.supports.project(&mut load);
        analysis
            .hierarchy
            .solve(&load, adjoint, analysis.tolerance, 2000, control)?;
        // Implicit: −λᵀ ∂K/∂ρ u.
        let coupled = cell_couplings(grid, analysis.k0, adjoint, u, points.roles, points.threads);
        for ((slot, &rho), &coupled) in d_physical.iter_mut().zip(physical).zip(&coupled) {
            *slot -= analysis.penalty
                * rho.clamp(0.0, 1.0).powf(analysis.penalty - 1.0)
                * (points.youngs - analysis.void_youngs)
                * coupled;
        }
    }
    Ok(StressMeasure {
        norm,
        max,
        d_physical,
    })
}

/// The largest von Mises stress (relaxed, `ρ^q` times the solid's) of the
/// design voxels over the load cases.
pub fn largest(points: &Points, physical: &[f64], displacements: &[Vec<f64>]) -> f64 {
    let mut max: f64 = 0.0;
    for u in displacements {
        for (stresses, &rho) in points.solid(u).iter().zip(physical) {
            max = max.max(relaxed(rho) * stresses.iter().copied().fold(0.0, f64::max));
        }
    }
    max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_centre_stress_is_the_elements() {
        let (h, nu) = (2.0, 0.3);
        let matrix = centre_stress_matrix(h, nu);
        let u: [f64; 24] = std::array::from_fn(|i| ((i as f64 + 0.3) * 0.618_034).fract() - 0.5);
        let mut s = [0.0; 6];
        for (row, value) in s.iter_mut().enumerate() {
            *value = (0..24).map(|c| matrix[row][c] * u[c]).sum();
        }
        let ours = von_mises(&s).0;
        let element = crate::topology::hex::centre_von_mises(h, 1.0, nu, &u);
        assert!((ours - element).abs() < 1e-12 * element, "{ours} {element}");
    }

    #[test]
    fn von_mises_derivatives_match_differences() {
        let s = [3.0, -1.0, 0.5, 0.7, -0.2, 1.1];
        let (_, gradient) = von_mises(&s);
        for i in 0..6 {
            let (mut up, mut down) = (s, s);
            up[i] += 1e-6;
            down[i] -= 1e-6;
            let numeric = (von_mises(&up).0 - von_mises(&down).0) / 2e-6;
            assert!(
                (numeric - gradient[i]).abs() < 1e-7,
                "{i}: {numeric} {}",
                gradient[i]
            );
        }
        // Uniaxial: the stress itself.
        assert!((von_mises(&[5.0, 0.0, 0.0, 0.0, 0.0, 0.0]).0 - 5.0).abs() < 1e-12);
        assert_eq!(von_mises(&[0.0; 6]), (0.0, [0.0; 6]));
    }
}
