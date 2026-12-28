// SPDX-License-Identifier: MIT
//! A limit for every voxel's stress (mitcad#6645), for the lightest shape.
//!
//! One norm over all voxels ([`super::stress`]) is enough to keep a stiffest
//! design's peaks down, but it settles for a lightest one that is too heavy:
//! many voxels at four fifths of the limit weigh in it as much as a few at
//! all of it, so strands that carry little are never taken away (a pulled
//! bar came out a quarter to a third too heavy, whatever the norm's
//! exponent). With a limit of its own a voxel that has stress to spare asks
//! for nothing.
//!
//! So many limits are held by an augmented Lagrangian, which needs one
//! adjoint solve per load case for all of them. Written from F. V. Senhora,
//! O. Giraldo-Londoño, I. F. M. Menezes and G. H. Paulino, "Topology
//! optimization with local stress constraints: a stress aggregation-free
//! approach", Struct. Multidisc. Optim. 62, 2020:
//!
//! - **The limit** of a corner whose solid stress is `s` times the allowed:
//!   `g = ρ (Λ³ + Λ) ≤ 0`, `Λ = s − 1`. It fades with the density, so an
//!   emptied voxel has none, and grows with the third power of how far it is
//!   passed.
//! - **The function** made least in the place of the volume `V`:
//!   `V + 1/N Σ (λ h + μ/2 h²)`, `h = max(g, −λ/μ)`, over every corner and
//!   load case, `N` the design's voxels.
//! - **The multipliers** ([`Multipliers`]): after every [`EVERY`] iterations
//!   `λ ← max(λ + μ g, 0)` and `μ` a little larger. They start low
//!   ([`FIRST_PENALTY`]): with a high `μ` the first designs, soft and grey,
//!   leave multipliers behind that keep the later ones too heavy.
//!
//! **What is judged** is what the body's factor is judged by: not the
//! corners the kept regions hold, and of the voxels beside those only the
//! mean stress (the one at their centre), as the kept material stiffens what
//! touches it and raises the stress at its edge. Without a limit there a
//! neck would form.

use super::stress::{self, StressMatrix};
use super::{Role, VoxelGrid, cell_couplings, for_cells};
use crate::control::Control;
use crate::error::FeaError;

/// The iterations between two updates of the multipliers.
pub const EVERY: usize = 5;
/// The penalty `μ` a search starts with, what it grows by at every update,
/// and the most it grows to.
const FIRST_PENALTY: f64 = 3.0;
const GROWTH: f64 = 1.05;
const LARGEST_PENALTY: f64 = 1e4;

/// The multipliers of the limits.
#[derive(Clone, Debug)]
pub struct Multipliers {
    /// Per load case each voxel's corners.
    stress: Vec<Vec<[f64; 8]>>,
    penalty: f64,
}

impl Multipliers {
    /// None yet, for so many load cases of so many voxels.
    pub fn new(cases: usize, voxels: usize) -> Self {
        Self {
            stress: vec![vec![[0.0; 8]; voxels]; cases],
            penalty: FIRST_PENALTY,
        }
    }

    /// `λ h + μ/2 h²` of a limit `g` with the multiplier `lambda`, and its
    /// derivative by `g`.
    fn term(&self, lambda: f64, g: f64) -> (f64, f64) {
        let least = -lambda / self.penalty;
        if g > least {
            (
                g * (lambda + 0.5 * self.penalty * g),
                lambda + self.penalty * g,
            )
        } else {
            (least * (lambda + 0.5 * self.penalty * least), 0.0)
        }
    }

    /// Takes the limits of the last design in, [`LocalStress::limits`].
    pub fn learn(&mut self, limits: &[Vec<[f64; 8]>]) {
        let penalty = self.penalty;
        for (case, reached) in self.stress.iter_mut().zip(limits) {
            for (corners, reached) in case.iter_mut().zip(reached) {
                for (lambda, g) in corners.iter_mut().zip(reached) {
                    *lambda = (*lambda + penalty * g).max(0.0);
                }
            }
        }
        self.penalty = (GROWTH * penalty).min(LARGEST_PENALTY);
    }
}

/// Each voxel that is not kept but touches a kept one.
pub fn beside_kept(grid: &VoxelGrid, roles: &[Role], kept: &[bool]) -> Vec<bool> {
    (0..roles.len())
        .map(|cell| {
            roles[cell] == Role::Design
                && grid
                    .cell_nodes(grid.cell_coords(cell))
                    .iter()
                    .any(|&node| kept[node])
        })
        .collect()
}

/// Where a design's stresses are judged.
#[derive(Clone, Copy)]
pub struct Judged<'a> {
    /// [`beside_kept`].
    pub beside: &'a [bool],
    /// [`stress::centre_stress_matrix`].
    pub centre: &'a StressMatrix,
    /// The stress a voxel may have.
    pub allowed: f64,
}

/// A design's stresses against their limits.
pub struct LocalStress {
    /// The largest stress over the allowed one, relaxed as
    /// [`super::stress`]'s.
    pub used: f64,
    /// `g` per load case and corner; 0 where none is judged.
    pub limits: Vec<Vec<[f64; 8]>>,
    /// The limits' part of the function made least, with its derivatives by
    /// each voxel's physical density.
    pub value: f64,
    pub d_physical: Vec<f64>,
}

/// The stresses of the physical densities `physical` with each load case's
/// displacements against the limits of `multipliers` (one adjoint solve per
/// case, started from `adjoints`, which keep the solutions).
pub fn measure(
    analysis: &stress::Analysis,
    judged: &Judged,
    multipliers: &Multipliers,
    physical: &[f64],
    displacements: &[Vec<f64>],
    adjoints: &mut [Vec<f64>],
    control: &Control,
) -> Result<LocalStress, FeaError> {
    let points = &analysis.points;
    let grid = points.grid;
    let count = grid.cell_count();
    let designed = points
        .roles
        .iter()
        .filter(|role| **role == Role::Design)
        .count()
        .max(1) as f64;
    let matrix = |cell: usize, corner: usize| -> &StressMatrix {
        if judged.beside[cell] {
            judged.centre
        } else {
            &points.stress[corner]
        }
    };
    // The solid material's stress over the allowed one at the corners judged.
    let uses_of = |u: &[f64]| -> Vec<[f64; 8]> {
        for_cells(count, points.threads, [0.0; 8], &|cell| {
            if points.roles[cell] != Role::Design {
                return [0.0; 8];
            }
            let (nodes, ue) = stress::gather(grid, u, cell);
            std::array::from_fn(|a| {
                if !judged.beside[cell] && points.kept[nodes[a]] {
                    0.0
                } else {
                    let s = stress::stress_of(matrix(cell, a), &ue);
                    points.youngs * stress::von_mises(&s).0 / judged.allowed
                }
            })
        })
    };
    let mut used: f64 = 0.0;
    let mut value = 0.0;
    let mut limits = Vec::with_capacity(displacements.len());
    let mut d_physical = vec![0.0; count];
    for ((u, adjoint), lambdas) in displacements
        .iter()
        .zip(adjoints.iter_mut())
        .zip(&multipliers.stress)
    {
        control.check()?;
        let uses = uses_of(u);
        let mut reached = vec![[0.0; 8]; count];
        // The adjoint load: the terms' derivatives to the displacements.
        let mut load = vec![0.0; u.len()];
        for (cell, corners) in uses.iter().enumerate() {
            if points.roles[cell] != Role::Design {
                continue;
            }
            let rho = physical[cell].clamp(0.0, 1.0);
            let (nodes, ue) = stress::gather(grid, u, cell);
            for (a, &s) in corners.iter().enumerate() {
                if !judged.beside[cell] && points.kept[nodes[a]] {
                    continue;
                }
                used = used.max(stress::relaxed(rho) * s);
                let over = s - 1.0;
                let shape = over * over * over + over;
                let g = rho * shape;
                reached[cell][a] = g;
                let (term, by_limit) = multipliers.term(lambdas[cell][a], g);
                value += term / designed;
                if by_limit == 0.0 {
                    continue;
                }
                d_physical[cell] += by_limit * shape / designed;
                let by_use = by_limit * rho * (3.0 * over * over + 1.0) / designed;
                if by_use == 0.0 || s <= 0.0 {
                    continue;
                }
                let matrix = matrix(cell, a);
                let (_, gradient) = stress::von_mises(&stress::stress_of(matrix, &ue));
                let scale = by_use * points.youngs / judged.allowed;
                for (b, &node) in nodes.iter().enumerate() {
                    for c in 0..3 {
                        let along: f64 = (0..6)
                            .map(|row| matrix[row][3 * b + c] * gradient[row])
                            .sum();
                        load[3 * node + c] += scale * along;
                    }
                }
            }
        }
        limits.push(reached);
        analysis.supports.project(&mut load);
        analysis
            .hierarchy
            .solve(&load, adjoint, analysis.tolerance, 2000, control)?;
        // −λᵀ ∂K/∂ρ u.
        let coupled = cell_couplings(grid, analysis.k0, adjoint, u, points.roles, points.threads);
        for ((slot, &rho), &coupled) in d_physical.iter_mut().zip(physical).zip(&coupled) {
            *slot -= analysis.penalty
                * rho.clamp(0.0, 1.0).powf(analysis.penalty - 1.0)
                * (points.youngs - analysis.void_youngs)
                * coupled;
        }
    }
    Ok(LocalStress {
        used,
        limits,
        value,
        d_physical,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limits_term_goes_on_smoothly_and_its_multiplier_follows_it() {
        let mut multipliers = Multipliers::new(1, 1);
        multipliers.learn(&[vec![[0.5; 8]]]);
        assert!((multipliers.stress[0][0][3] - 0.5 * FIRST_PENALTY).abs() < 1e-12);
        assert!((multipliers.penalty - GROWTH * FIRST_PENALTY).abs() < 1e-12);
        // Flat where the limit has more to spare than its multiplier asks.
        let lambda = 1.5;
        let least = -lambda / multipliers.penalty;
        let (value, slope) = multipliers.term(lambda, least - 0.1);
        assert_eq!(slope, 0.0);
        assert!((value + 0.5 * lambda * lambda / multipliers.penalty).abs() < 1e-12);
        for g in [least + 0.01, 0.0, 0.7] {
            let step = 1e-6;
            let numeric = (multipliers.term(lambda, g + step).0
                - multipliers.term(lambda, g - step).0)
                / (2.0 * step);
            assert!((numeric - multipliers.term(lambda, g).1).abs() < 1e-7);
        }
        // A limit kept with much to spare loses its multiplier.
        multipliers.learn(&[vec![[-2.0; 8]]]);
        assert_eq!(multipliers.stress[0][0], [0.0; 8]);
    }
}
