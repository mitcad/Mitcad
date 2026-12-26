// SPDX-License-Identifier: MIT
//! Plasticity of the nonlinear analysis (mitcad#1335 section 11,
//! mitcad#3279): von Mises (J2) plasticity with isotropic hardening, the
//! yield stress a piecewise linear function of the equivalent plastic
//! strain, integrated by the radial return mapping with its consistent
//! (algorithmic) tangent. Written from the textbooks: Simo and Hughes,
//! "Computational Inelasticity" (1998), section 3.3, and de Souza Neto,
//! Perić and Owen, "Computational Methods for Plasticity" (2008), chapter
//! 7 (the return mapping of its section 7.3.2 and the tangent of its
//! equation 7.120).
//!
//! The strain is split additively into an elastic and a plastic part. In a
//! small-displacement analysis the strain is the small strain; with large
//! displacements it is the logarithmic strain, and the stress the one that
//! does its work: of a metal as good as the true stress, as its volume
//! hardly changes (`log_strain.rs`).
//!
//! Tensors are by their components xx, yy, zz, xy, yz, zx (a strain's
//! shear entries are the tensor ones, half the engineering shears). The
//! tangent maps the strain's engineering components (xx, yy, zz, 2xy,
//! 2yz, 2zx) to the stress's.

use crate::error::FeaError;
use crate::material::Elastic;

/// How a body's material hardens once it yields.
#[derive(Clone, Debug, PartialEq)]
pub enum Hardening {
    /// Two straight lines: the elastic one up to the yield strength, then
    /// one of slope `tangent_modulus` (0: perfectly plastic).
    Bilinear {
        /// The stress at which the material yields.
        yield_strength: f64,
        /// The slope of the stress–strain line past yield (below Young's
        /// modulus).
        tangent_modulus: f64,
    },
    /// A uniaxial stress–strain curve from a tensile test: (total strain,
    /// stress) points, the strain logarithmic and the stress true (over the
    /// section as it is). The first is the yield point; the stress may not
    /// fall along the curve, and past its last point it stays at the last
    /// value.
    Curve(Vec<[f64; 2]>),
}

/// The yield stress as a function of the equivalent plastic strain:
/// straight lines through `points` (plastic strain, stress), then
/// `final_slope` past the last point.
#[derive(Clone, Debug, PartialEq)]
pub struct YieldCurve {
    points: Vec<(f64, f64)>,
    final_slope: f64,
}

impl YieldCurve {
    /// The yield stress at equivalent plastic strain `alpha` and the slope
    /// there (the hardening modulus).
    pub fn at(&self, alpha: f64) -> (f64, f64) {
        let segment = self.segment(alpha);
        let (start, stress) = self.points[segment];
        let slope = self.slope(segment);
        (stress + slope * (alpha - start), slope)
    }

    /// The initial yield stress.
    pub fn initial(&self) -> f64 {
        self.points[0].1
    }

    /// The equivalent plastic strain of the last point, past which nothing
    /// is known of the material; none for a law of straight lines without
    /// an end.
    pub fn end(&self) -> Option<f64> {
        let (strain, _) = *self.points.last()?;
        (self.points.len() > 1).then_some(strain)
    }

    /// The segment `alpha` lies on: the last point at or before it.
    fn segment(&self, alpha: f64) -> usize {
        self.points
            .iter()
            .rposition(|(start, _)| *start <= alpha)
            .unwrap_or(0)
    }

    fn slope(&self, segment: usize) -> f64 {
        match self.points.get(segment + 1) {
            Some(next) => {
                let here = self.points[segment];
                (next.1 - here.1) / (next.0 - here.0)
            }
            None => self.final_slope,
        }
    }

    /// The plastic strain increment `Δγ` that brings a trial equivalent
    /// stress `q` back onto the yield surface from `alpha`:
    /// `q − 3μ Δγ = σ_y(alpha + Δγ)`, exact on the piecewise linear curve
    /// (segment after segment). Also returns the slope at the end.
    pub(crate) fn return_increment(&self, q: f64, alpha: f64, mu: f64) -> (f64, f64) {
        let mut segment = self.segment(alpha);
        loop {
            let (start, stress) = self.points[segment];
            let slope = self.slope(segment);
            let gamma = (q - stress - slope * (alpha - start)) / (3.0 * mu + slope);
            match self.points.get(segment + 1) {
                Some(next) if alpha + gamma > next.0 => segment += 1,
                _ => return (gamma.max(0.0), slope),
            }
        }
    }
}

impl Hardening {
    /// The yield curve of a material of Young's modulus `youngs`, or a
    /// plain refusal naming what is wrong (`name` the material's).
    pub fn yield_curve(&self, youngs: f64, name: &str) -> Result<YieldCurve, FeaError> {
        match self {
            Hardening::Bilinear {
                yield_strength,
                tangent_modulus,
            } => {
                if !(yield_strength.is_finite() && *yield_strength > 0.0) {
                    return Err(FeaError::Material(format!(
                        "the yield strength of {name} must be positive for plasticity"
                    )));
                }
                if !(tangent_modulus.is_finite()
                    && *tangent_modulus >= 0.0
                    && *tangent_modulus < youngs)
                {
                    return Err(FeaError::Material(format!(
                        "the tangent modulus of {name} must be 0 or more and below its Young's modulus"
                    )));
                }
                // The slope over the plastic strain: E Et / (E − Et).
                let hardening = youngs * tangent_modulus / (youngs - tangent_modulus);
                Ok(YieldCurve {
                    points: vec![(0.0, *yield_strength)],
                    final_slope: hardening,
                })
            }
            Hardening::Curve(points) => {
                let Some(first) = points.first() else {
                    return Err(FeaError::Material(format!(
                        "the stress–strain curve of {name} has no points"
                    )));
                };
                if points
                    .iter()
                    .flatten()
                    .any(|value| !value.is_finite() || *value < 0.0)
                {
                    return Err(FeaError::Material(format!(
                        "the stress–strain curve of {name} must have finite strains and stresses of 0 or more"
                    )));
                }
                if first[1] <= 0.0 {
                    return Err(FeaError::Material(format!(
                        "the stress–strain curve of {name} must start at a positive yield stress"
                    )));
                }
                // Plastic strain = total strain − stress / E, the first
                // point's taken as zero (the curve starts at yield).
                let offset = first[0] - first[1] / youngs;
                let mut list: Vec<(f64, f64)> = Vec::with_capacity(points.len());
                for [strain, stress] in points {
                    let plastic = (strain - stress / youngs - offset).max(0.0);
                    if let Some(&(last_plastic, last_stress)) = list.last() {
                        if *stress < last_stress {
                            return Err(FeaError::Material(format!(
                                "the stress–strain curve of {name} must not fall: a material that softens cannot be analysed"
                            )));
                        }
                        if plastic <= last_plastic {
                            return Err(FeaError::Material(format!(
                                "the stress–strain curve of {name} must have its points past yield in order of growing plastic strain (each point's strain must grow by more than its stress over Young's modulus)"
                            )));
                        }
                    }
                    list.push((plastic, *stress));
                }
                Ok(YieldCurve {
                    points: list,
                    final_slope: 0.0,
                })
            }
        }
    }
}

/// The plastic state of one integration point: the plastic strain (tensor
/// components) and the equivalent plastic strain.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointState {
    /// The plastic strain.
    pub plastic: [f64; 6],
    /// The equivalent plastic strain (accumulated, `∫ √(2/3 ε̇p:ε̇p) dt`).
    pub alpha: f64,
}

/// The stress, tangent and state after a strain.
#[derive(Clone, Copy, Debug)]
pub struct Update {
    /// The stress (tensor components).
    pub stress: [f64; 6],
    /// The consistent tangent `∂stress/∂strain`, on the strain's
    /// engineering components.
    pub tangent: [[f64; 6]; 6],
    /// The new state.
    pub state: PointState,
}

/// `a : b` of two symmetric tensors by their components.
fn contract(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + 2.0 * (a[3] * b[3] + a[4] * b[4] + a[5] * b[5])
}

/// The isotropic elastic tangent on engineering strain components.
pub fn elastic_tangent(elastic: Elastic) -> [[f64; 6]; 6] {
    let Elastic { lambda, mu } = elastic;
    let mut d = [[0.0; 6]; 6];
    for i in 0..3 {
        for j in 0..3 {
            d[i][j] = lambda;
        }
        d[i][i] += 2.0 * mu;
        d[i + 3][i + 3] = mu;
    }
    d
}

/// The stress of the strain `strain` (tensor components) from the
/// converged state `committed`: elastic when `curve` is none or the trial
/// stress lies within the yield surface, else returned radially onto it.
pub fn update(
    elastic: Elastic,
    curve: Option<&YieldCurve>,
    strain: [f64; 6],
    committed: &PointState,
) -> Update {
    let Elastic { lambda, mu } = elastic;
    let mut elastic_strain = strain;
    for (e, p) in elastic_strain.iter_mut().zip(&committed.plastic) {
        *e -= p;
    }
    let trace = elastic_strain[0] + elastic_strain[1] + elastic_strain[2];
    let bulk = lambda + 2.0 * mu / 3.0;
    let mean = bulk * trace;
    // The trial deviatoric stress 2μ dev(εe).
    let mut deviator = [0.0; 6];
    for i in 0..6 {
        deviator[i] = 2.0 * mu * elastic_strain[i];
    }
    for value in &mut deviator[..3] {
        *value -= 2.0 * mu * trace / 3.0;
    }
    let size = contract(&deviator, &deviator).sqrt();
    let q = (1.5f64).sqrt() * size;
    let elastic_result = |deviator: [f64; 6]| {
        let mut stress = deviator;
        for value in &mut stress[..3] {
            *value += mean;
        }
        stress
    };
    let Some(curve) = curve else {
        return Update {
            stress: elastic_result(deviator),
            tangent: elastic_tangent(elastic),
            state: *committed,
        };
    };
    let (yield_stress, _) = curve.at(committed.alpha);
    // A trial stress on the surface within rounding stays elastic.
    if q <= yield_stress * (1.0 + 1e-10) || size == 0.0 {
        return Update {
            stress: elastic_result(deviator),
            tangent: elastic_tangent(elastic),
            state: *committed,
        };
    }
    let (gamma, slope) = curve.return_increment(q, committed.alpha, mu);
    let normal = deviator.map(|value| value / size);
    let theta = 1.0 - 3.0 * mu * gamma / q;
    let mut state = *committed;
    let flow = (1.5f64).sqrt() * gamma;
    for (p, n) in state.plastic.iter_mut().zip(&normal) {
        *p += flow * n;
    }
    state.alpha += gamma;
    let stress = elastic_result(deviator.map(|value| theta * value));
    // D = K 1⊗1 + 2μθ I_dev + 6μ²(Δγ/q − 1/(3μ + H)) n⊗n.
    let beta = 6.0 * mu * mu * (gamma / q - 1.0 / (3.0 * mu + slope));
    let mut tangent = [[0.0; 6]; 6];
    for i in 0..6 {
        for j in 0..6 {
            let mut value = beta * normal[i] * normal[j];
            if i < 3 && j < 3 {
                value += bulk - 2.0 * mu * theta / 3.0;
            }
            if i == j {
                value += if i < 3 { 2.0 * mu * theta } else { mu * theta };
            }
            tangent[i][j] = value;
        }
    }
    Update {
        stress,
        tangent,
        state,
    }
}

/// The von Mises equivalent of a stress (tensor components).
pub fn equivalent(stress: &[f64; 6]) -> f64 {
    let mean = (stress[0] + stress[1] + stress[2]) / 3.0;
    let mut deviator = *stress;
    for value in &mut deviator[..3] {
        *value -= mean;
    }
    (1.5 * contract(&deviator, &deviator)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steel() -> Elastic {
        crate::Material {
            name: "steel".into(),
            youngs_modulus: Some(200_000.0),
            poisson_ratio: Some(0.3),
            ..Default::default()
        }
        .elastic()
        .unwrap()
    }

    fn bilinear() -> YieldCurve {
        Hardening::Bilinear {
            yield_strength: 250.0,
            tangent_modulus: 2000.0,
        }
        .yield_curve(200_000.0, "steel")
        .unwrap()
    }

    #[test]
    fn elastic_below_yield_is_hookes_law() {
        let elastic = steel();
        let strain = [5e-4, -1e-4, 2e-4, 1e-4, 0.0, -3e-5];
        let update = update(elastic, Some(&bilinear()), strain, &PointState::default());
        let hooke = crate::element::stress_of(strain, elastic);
        for (a, b) in update.stress.iter().zip(hooke) {
            assert!((a - b).abs() < 1e-9, "{a} {b}");
        }
        assert_eq!(update.state, PointState::default());
    }

    /// Total strain less the elastic one: 0.05 − 320 / 200 000 less the
    /// first point's 0.00125 − 250 / 200 000 = 0.
    #[test]
    fn a_curve_ends_at_its_last_points_plastic_strain() {
        let curve = Hardening::Curve(vec![[0.00125, 250.0], [0.05, 320.0]])
            .yield_curve(200_000.0, "steel")
            .unwrap();
        assert!((curve.end().unwrap() - 0.0484).abs() < 1e-12);
        assert_eq!(bilinear().end(), None);
    }

    #[test]
    fn returned_stress_lies_on_the_hardened_surface() {
        let elastic = steel();
        let curve = bilinear();
        let strain = [8e-3, -2e-3, -1e-3, 3e-3, 1e-3, -2e-3];
        let update = update(elastic, Some(&curve), strain, &PointState::default());
        let (yield_stress, _) = curve.at(update.state.alpha);
        let q = equivalent(&update.stress);
        assert!(update.state.alpha > 0.0);
        assert!(
            (q - yield_stress).abs() < 1e-8 * yield_stress,
            "{q} {yield_stress}"
        );
        // The plastic strain is deviatoric and its equivalent the
        // increment of alpha.
        let p = update.state.plastic;
        assert!((p[0] + p[1] + p[2]).abs() < 1e-14);
        let equivalent_plastic = (2.0 / 3.0 * contract(&p, &p)).sqrt();
        assert!((equivalent_plastic - update.state.alpha).abs() < 1e-12);
    }

    /// The consistent tangent is the derivative of the return mapping:
    /// central differences of the stress on each engineering strain
    /// component.
    #[test]
    fn consistent_tangent_matches_differences() {
        let elastic = steel();
        let committed = PointState {
            plastic: [1e-3, -5e-4, -5e-4, 2e-4, 0.0, 1e-4],
            alpha: 1.2e-3,
        };
        let curves = [
            bilinear(),
            Hardening::Curve(vec![
                [0.00125, 250.0],
                [0.004, 280.0],
                [0.02, 300.0],
                [0.06, 310.0],
            ])
            .yield_curve(200_000.0, "steel")
            .unwrap(),
        ];
        let strain = [9e-3, -3e-3, -2e-3, 2.5e-3, -1e-3, 1.5e-3];
        for curve in &curves {
            let base = update(elastic, Some(curve), strain, &committed);
            assert!(base.state.alpha > committed.alpha);
            let h = 1e-8;
            for j in 0..6 {
                // Engineering component j: a tensor shear moves by half.
                let step = if j < 3 { h } else { 0.5 * h };
                let mut plus = strain;
                plus[j] += step;
                let mut minus = strain;
                minus[j] -= step;
                let up = update(elastic, Some(curve), plus, &committed).stress;
                let down = update(elastic, Some(curve), minus, &committed).stress;
                for i in 0..6 {
                    let difference = (up[i] - down[i]) / (2.0 * h);
                    let scale = base.tangent[i][j].abs().max(1000.0);
                    assert!(
                        (difference - base.tangent[i][j]).abs() < 1e-4 * scale,
                        "D[{i}][{j}] = {} by differences {difference}",
                        base.tangent[i][j]
                    );
                }
            }
        }
    }

    #[test]
    fn curve_points_become_plastic_strains() {
        let curve = Hardening::Curve(vec![[0.00125, 250.0], [0.01125, 270.0]])
            .yield_curve(200_000.0, "steel")
            .unwrap();
        // The second point's plastic strain: 0.01125 − 270 / 200000.
        let plastic = 0.01125 - 270.0 / 200_000.0;
        let (stress, slope) = curve.at(0.5 * plastic);
        assert!((stress - 260.0).abs() < 1e-9);
        assert!((slope - 20.0 / plastic).abs() < 1e-6);
        // Past the last point the stress stays.
        assert_eq!(curve.at(1.0), (270.0, 0.0));
    }

    #[test]
    fn wrong_hardening_is_refused_in_words() {
        let falling = Hardening::Curve(vec![[0.00125, 250.0], [0.01, 240.0]]);
        let e = falling.yield_curve(200_000.0, "Mild steel").unwrap_err();
        assert!(e.to_string().contains("must not fall"), "{e}");
        let steep = Hardening::Bilinear {
            yield_strength: 250.0,
            tangent_modulus: 300_000.0,
        };
        let e = steep.yield_curve(200_000.0, "Mild steel").unwrap_err();
        assert!(e.to_string().contains("tangent modulus"), "{e}");
    }
}
