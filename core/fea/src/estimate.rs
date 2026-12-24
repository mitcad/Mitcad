// SPDX-License-Identifier: MIT
//! The Zienkiewicz–Zhu error estimate (mitcad#1335 section 7.5,
//! mitcad#3283), from Zienkiewicz and Zhu, "A simple error estimator and
//! adaptive procedure for practical engineering analysis" (1987): the
//! stresses averaged at the nodes (per body, so never across a contact or
//! a material boundary) are taken as a better stress field, and an
//! element's error is the energy norm of the difference between that field
//! and the element's own stresses:
//! `η_e² = ∫_e (σ* − σ_h) : C⁻¹ : (σ* − σ_h) dV`, integrated with the
//! element's four-point rule. The relative error in the energy norm is
//! `√(Σ η_e² / (Σ η_e² + ‖u‖²))` with `‖u‖² = ∫ σ_h : C⁻¹ : σ_h dV`.
//!
//! [`refined_sizes`] turns the estimate into the element sizes a new mesh
//! should have to meet a target relative error, by the estimate's
//! convergence rate for quadratic elements (the error per element falls
//! with the square of its size).

use mitcad_vec3 as v3;

use crate::analysis::{StaticResult, ThermalStrain};
use crate::element::{self, GAUSS4};
use crate::error::FeaError;
use crate::material::Elastic;
use crate::mesh::Mesh;
use crate::setup::StaticProblem;
use crate::tensor::SymTensor;

/// An analysis' error estimate.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorEstimate {
    /// Each element's error in the energy norm (`η_e`).
    pub elements: Vec<f64>,
    /// The squared energy norm of the solution (`‖u‖²`).
    pub energy: f64,
    /// The relative error in the energy norm (0 to 1).
    pub relative: f64,
}

impl ErrorEstimate {
    /// The element with the largest error and its share of the whole
    /// error (`η_e² / Σ η²`).
    pub fn worst(&self) -> Option<(usize, f64)> {
        let total: f64 = self.elements.iter().map(|e| e * e).sum();
        self.elements
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(element, e)| (element, if total > 0.0 { e * e / total } else { 0.0 }))
    }
}

/// `σ : C⁻¹ : σ` of an isotropic material: `(Σ σ_ij² − λ/(3λ + 2μ) (tr σ)²)
/// / (2μ)`.
fn energy_density(stress: &[f64; 6], elastic: Elastic) -> f64 {
    let Elastic { lambda, mu } = elastic;
    let [xx, yy, zz, xy, yz, zx] = *stress;
    let squares = xx * xx + yy * yy + zz * zz + 2.0 * (xy * xy + yz * yz + zx * zx);
    let trace = xx + yy + zz;
    (squares - lambda / (3.0 * lambda + 2.0 * mu) * trace * trace) / (2.0 * mu)
}

/// The estimates of several load cases as one: each case's error and energy
/// against its own energy, so that a small load counts as much as a large
/// one, and added up. A single case's as it is; none of none.
pub fn combined(mut estimates: Vec<ErrorEstimate>) -> Option<ErrorEstimate> {
    if estimates.len() < 2 {
        return estimates.pop();
    }
    let count = estimates.first()?.elements.len();
    let mut squares = vec![0.0; count];
    let mut energy = 0.0;
    for estimate in &estimates {
        let error: f64 = estimate.elements.iter().map(|e| e * e).sum();
        let whole = error + estimate.energy;
        if whole <= 0.0 {
            continue;
        }
        for (sum, e) in squares.iter_mut().zip(&estimate.elements) {
            *sum += e * e / whole;
        }
        energy += estimate.energy / whole;
    }
    let error: f64 = squares.iter().sum();
    Some(ErrorEstimate {
        elements: squares.into_iter().map(f64::sqrt).collect(),
        energy,
        relative: if error + energy > 0.0 {
            (error / (error + energy)).sqrt()
        } else {
            0.0
        },
    })
}

/// The estimate of `result`, a load case of `problem`.
pub fn zz_estimate(
    problem: &StaticProblem,
    result: &StaticResult,
) -> Result<ErrorEstimate, FeaError> {
    zz_estimate_heated(problem, result, None)
}

/// [`zz_estimate`] of bodies expanded by `thermal`: the elements' own
/// stresses are those of the strain less the thermal one.
pub fn zz_estimate_heated(
    problem: &StaticProblem,
    result: &StaticResult,
    thermal: Option<&ThermalStrain>,
) -> Result<ErrorEstimate, FeaError> {
    let mesh = &problem.mesh;
    let mut elastic = Vec::with_capacity(problem.bodies.len());
    for body in &problem.bodies {
        let material = problem
            .materials
            .get(body.material)
            .ok_or_else(|| FeaError::Material(format!("body {} has no material", body.name)))?;
        elastic.push(material.elastic()?);
    }
    let recovered: Vec<SymTensor> = result.nodal_stress(mesh);
    let mut elements = Vec::with_capacity(mesh.elements.len());
    let mut energy = 0.0;
    let mut error = 0.0;
    for (index, tet) in mesh.elements.iter().enumerate() {
        let points = mesh.element_points(index);
        let u = tet.nodes.map(|node| result.displacement[node]);
        let material = elastic[tet.body];
        let expanded = thermal.map_or([0.0; 10], |thermal| thermal.element_strain(tet));
        let mut eta = 0.0;
        for (xi, weight) in GAUSS4 {
            let geometry = element::geometry_at(&points, xi)
                .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
            let mut strain = element::strain_at(&points, &u, xi)
                .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
            let n = element::shape(xi);
            let heat: f64 = n.iter().zip(&expanded).map(|(n, e)| n * e).sum();
            for value in &mut strain[..3] {
                *value -= heat;
            }
            let own = element::stress_of(strain, material);
            let mut smooth = [0.0; 6];
            for (node, value) in tet.nodes.iter().zip(n) {
                for (s, r) in smooth.iter_mut().zip(recovered[*node].0) {
                    *s += value * r;
                }
            }
            let difference: [f64; 6] = std::array::from_fn(|k| smooth[k] - own[k]);
            let dv = weight * geometry.det;
            eta += dv * energy_density(&difference, material);
            energy += dv * energy_density(&own, material);
        }
        let eta = eta.max(0.0);
        error += eta;
        elements.push(eta.sqrt());
    }
    let relative = if error + energy > 0.0 {
        (error / (error + energy)).sqrt()
    } else {
        0.0
    };
    Ok(ErrorEstimate {
        elements,
        energy,
        relative,
    })
}

/// Each element's size: its longest corner-to-corner edge.
pub fn element_sizes(mesh: &Mesh) -> Vec<f64> {
    mesh.elements
        .iter()
        .map(|tet| {
            let corners = [0, 1, 2, 3].map(|k| mesh.nodes[tet.nodes[k]]);
            let mut longest: f64 = 0.0;
            for a in 0..4 {
                for b in a + 1..4 {
                    longest = longest.max(v3::distance(corners[a], corners[b]));
                }
            }
            longest
        })
        .collect()
}

/// The size each element of a new mesh should have so that the relative
/// error falls to `target` with the error spread evenly over the
/// elements: `h_new = h (η_allowed / η_e)^(1/2)` (quadratic elements),
/// where the error is above what is allowed; elsewhere the size stays. A
/// size never shrinks below a quarter of the element's in one step.
pub fn refined_sizes(mesh: &Mesh, estimate: &ErrorEstimate, target: f64) -> Vec<f64> {
    let sizes = element_sizes(mesh);
    let count = estimate.elements.len().max(1) as f64;
    let error: f64 = estimate.elements.iter().map(|e| e * e).sum();
    let allowed = target.max(0.0) * ((estimate.energy + error) / count).sqrt();
    sizes
        .iter()
        .zip(&estimate.elements)
        .map(|(h, eta)| {
            if *eta <= allowed || *eta == 0.0 {
                *h
            } else {
                h * (allowed / eta).sqrt().max(0.25)
            }
        })
        .collect()
}
