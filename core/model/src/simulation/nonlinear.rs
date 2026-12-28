// SPDX-License-Identifier: MIT
//! Nonlinear studies (mitcad#1335 section 11, mitcad#3279): large
//! displacements and plasticity. Their settings in the study
//! (`"nonlinear"` in the file form) and their solve through `mitcad-fea`
//! ([`mitcad_fea::solve_nonlinear`]).
//!
//! A nonlinear study applies one load case (its first, or every load when
//! it has none) in load steps from nothing to the full load: with large
//! displacements (by default) or small ones, and with the bodies listed
//! as plastic yielding by von Mises with isotropic hardening. A plastic
//! body hardens bilinearly (its yield strength, the material's unless the
//! study gives one, and a tangent modulus) or along a stress–strain curve.
//! The law comes from the body's material by default (mitcad#3354): a
//! plastic body that gives neither a tangent modulus nor a curve of its
//! own takes its material's stress–strain curve (mitcad#3353); the study's
//! own values stay as an override. A plastic body whose material gives no
//! curve either has no law, and the study's check says so.
//!
//! A body whose material is a rubber (mitcad#6434) follows its material's
//! law ([`super::rubber`]), and with large displacements the study's
//! contacts may open and slide.

use serde::{Deserialize, Serialize};

use super::problem::{SizedBy, solve_error};
use super::{BodyNames, SimulationStudy, StudyKind, SupportSpec};
use crate::ids::BodyUid;
use crate::material::MaterialProperties;
use mitcad_fea::{
    BodyLaws, Control, Hardening, NonlinearSettings, NonlinearSolution, Rubber, SolverSettings,
    StaticProblem,
};

/// The load steps of a nonlinear study by default.
pub const DEFAULT_STEPS: usize = 10;

/// Why a plastic body has no law (mitcad#3354): neither the study nor its
/// material gives one.
pub const NO_LAW: &str = "plasticity needs a stress–strain curve or a tangent modulus: the material gives no stress–strain curve and the study neither";

/// A plastic body of a nonlinear study and how it hardens: bilinear (a
/// tangent modulus) or along a stress–strain curve; neither: along its
/// material's stress–strain curve (mitcad#3354). It names a body, plastic
/// in every placement the study has it in (mitcad#3896).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlasticBody {
    pub body: BodyUid,
    /// The stress at which it yields (MPa); none: its material's yield
    /// strength. Bilinear hardening only (a curve starts at its yield), so
    /// it goes with a tangent modulus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_strength: Option<f64>,
    /// The slope of the stress–strain line past yield (MPa; 0: perfectly
    /// plastic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangent_modulus: Option<f64>,
    /// A uniaxial stress–strain curve instead: (strain, stress in MPa)
    /// points from the yield point on; past its last point the stress
    /// stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
}

impl PlasticBody {
    /// Whether it takes its law from its material (mitcad#3354): it gives
    /// neither a tangent modulus nor a stress–strain curve of its own.
    pub fn takes_material_law(&self) -> bool {
        self.tangent_modulus.is_none() && self.curve.is_empty()
    }

    /// The body as the solve reads it: one that takes its material's law
    /// gets `material_curve` (its material's stress–strain curve; empty:
    /// none, and it stays without a law); one with a law of its own stays
    /// as it is.
    pub fn with_material_curve(&self, material_curve: &[[f64; 2]]) -> PlasticBody {
        let mut body = self.clone();
        if body.takes_material_law() {
            body.curve = material_curve.to_vec();
        }
        body
    }
}

/// A plastic body's law as the Browser shows it (mitcad#3354): bilinear,
/// a curve or none, whether it is its material's, and what keeps it from
/// being used, in words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlasticLaw {
    pub body: BodyUid,
    /// `"bilinear"`, `"curve"`, or `"none"` when neither the study nor the
    /// material gives one.
    pub law: &'static str,
    /// Taken from the material: its stress–strain curve, or a bilinear
    /// law's yield strength.
    pub from_material: bool,
    /// Why the law cannot be used (none given, a curve the analysis
    /// refuses); none when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A plastic body's law with its material's values (mitcad#3354): the
/// study's own when it gives one, else the material's stress–strain curve.
pub fn law_of(plastic: &PlasticBody, material: &MaterialProperties) -> PlasticLaw {
    let resolved = plastic.with_material_curve(&material.stress_strain_curve);
    let (law, from_material) = if plastic.tangent_modulus.is_some() {
        ("bilinear", plastic.yield_strength.is_none())
    } else if !plastic.curve.is_empty() {
        ("curve", false)
    } else if !resolved.curve.is_empty() {
        ("curve", true)
    } else {
        ("none", false)
    };
    let problem = hardening_of(&resolved, material.yield_strength)
        .and_then(|hardening| match material.youngs_modulus {
            Some(youngs) => hardening
                .yield_curve(youngs, "the material")
                .map(|_| ())
                .map_err(|e| e.to_string()),
            None => Ok(()),
        })
        .err();
    PlasticLaw {
        body: plastic.body,
        law,
        from_material,
        problem,
    }
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

/// What a nonlinear study computes and how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyNonlinear {
    /// Large displacements (the total Lagrangian formulation, pressures
    /// that follow the deformed faces); else small ones.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub large_displacements: bool,
    /// The equal load steps; none: 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<usize>,
    /// Newton iterations a step may take before it is halved; none: 25.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_iterations: Option<usize>,
    /// How many times a step may be halved; none: 8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bisections: Option<usize>,
    /// The relative residual a step converges to; none: 1e-6.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    /// The load case applied; none: the study's first, or every load when
    /// it has no load cases.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_case: Option<String>,
    /// The plastic bodies; the others stay elastic.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plastic: Vec<PlasticBody>,
    /// The study's bodies' rubber laws in their order, from their materials
    /// (mitcad#6434): set by the document for the solve and its key, never
    /// written. Empty: none is of rubber.
    #[serde(skip)]
    pub rubber: Vec<Option<Rubber>>,
}

impl Default for StudyNonlinear {
    fn default() -> Self {
        Self {
            large_displacements: true,
            steps: None,
            max_iterations: None,
            max_bisections: None,
            tolerance: None,
            load_case: None,
            plastic: Vec::new(),
            rubber: Vec::new(),
        }
    }
}

impl StudyNonlinear {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The plastic settings of a body, if it is plastic.
    pub fn plastic_of(&self, body: BodyUid) -> Option<&PlasticBody> {
        self.plastic.iter().find(|p| p.body == body)
    }

    /// Why the settings cannot be kept for `study`, in words.
    pub fn check(&self, study: &SimulationStudy, names: &BodyNames<'_>) -> Result<(), String> {
        let name = &study.name;
        if let Some(steps) = self.steps
            && !(1..=mitcad_fea::nonlinear::MAX_STEPS).contains(&steps)
        {
            return Err(format!(
                "{name}: a nonlinear study takes 1 to {} load steps",
                mitcad_fea::nonlinear::MAX_STEPS
            ));
        }
        if let Some(iterations) = self.max_iterations
            && !(1..=mitcad_fea::nonlinear::MAX_ITERATIONS).contains(&iterations)
        {
            return Err(format!(
                "{name}: a load step takes 1 to {} iterations",
                mitcad_fea::nonlinear::MAX_ITERATIONS
            ));
        }
        if let Some(halvings) = self.max_bisections
            && halvings > mitcad_fea::nonlinear::MAX_BISECTIONS
        {
            return Err(format!(
                "{name}: a load step may be halved at most {} times",
                mitcad_fea::nonlinear::MAX_BISECTIONS
            ));
        }
        if let Some(tolerance) = self.tolerance
            && !(tolerance.is_finite() && tolerance > 0.0 && tolerance < 1.0)
        {
            return Err(format!(
                "{name}: the nonlinear tolerance must be between 0 and 1"
            ));
        }
        if let Some(case) = &self.load_case
            && !study.load_cases.iter().any(|c| c.name == *case)
        {
            return Err(format!("{name}: there is no load case {case}"));
        }
        for (i, plastic) in self.plastic.iter().enumerate() {
            let uid = plastic.body;
            let body = || names.body(uid);
            if self.plastic[..i].iter().any(|p| p.body == uid) {
                return Err(format!(
                    "{name}: plastic body {} is listed more than once",
                    body()
                ));
            }
            if !study.bodies.iter().any(|b| b.body == uid) {
                return Err(format!(
                    "{name}: plastic body {} is not one of the study's bodies",
                    body()
                ));
            }
            let positive = |value: Option<f64>| value.is_none_or(|v| v.is_finite() && v > 0.0);
            if !positive(plastic.yield_strength) {
                return Err(format!(
                    "{name}: the yield strength of plastic body {} must be positive",
                    body()
                ));
            }
            if let Some(tangent) = plastic.tangent_modulus
                && !(tangent.is_finite() && tangent >= 0.0)
            {
                return Err(format!(
                    "{name}: the tangent modulus of plastic body {} must be 0 or more",
                    body()
                ));
            }
            // Neither a tangent modulus nor a curve: the material's curve
            // (mitcad#3354), whose own yield point a yield strength of the
            // study's cannot replace.
            if plastic.tangent_modulus.is_some() && !plastic.curve.is_empty() {
                return Err(format!(
                    "{name}: plastic body {} takes a tangent modulus or a stress–strain curve, not both",
                    body()
                ));
            }
            if plastic.takes_material_law() && plastic.yield_strength.is_some() {
                return Err(format!(
                    "{name}: plastic body {}: a yield strength of its own goes with a tangent modulus; without one it takes its material's stress–strain curve",
                    body()
                ));
            }
            if !plastic.curve.is_empty() && plastic.yield_strength.is_some() {
                return Err(format!(
                    "{name}: plastic body {}: a stress–strain curve starts at its own yield point, so it takes no yield strength",
                    body()
                ));
            }
        }
        Ok(())
    }

    /// The solver's settings of the study.
    pub fn solver_settings(&self, study: &SimulationStudy) -> Result<NonlinearSettings, String> {
        let defaults = NonlinearSettings::default();
        Ok(NonlinearSettings {
            large_displacements: self.large_displacements,
            steps: self.steps.unwrap_or(DEFAULT_STEPS),
            max_iterations: self.max_iterations.unwrap_or(defaults.max_iterations),
            max_bisections: self.max_bisections.unwrap_or(defaults.max_bisections),
            tolerance: self.tolerance.unwrap_or(defaults.tolerance),
            load_case: case_index(study, self.load_case.as_deref())?,
        })
    }
}

/// The index of the study's load case `name` in the solver's cases (the
/// study's in order, or the one case of every load when it has none).
fn case_index(study: &SimulationStudy, name: Option<&str>) -> Result<usize, String> {
    match name {
        None => Ok(0),
        Some(name) => study
            .load_cases
            .iter()
            .position(|c| c.name == name)
            .ok_or_else(|| format!("there is no load case {name}")),
    }
}

/// The hardening of a plastic body with `material_yield` its material's
/// yield strength (none: not given). `plastic` is as the solve reads it
/// ([`PlasticBody::with_material_curve`]): one still without a tangent
/// modulus or a curve has no law, which is refused in words.
pub fn hardening_of(
    plastic: &PlasticBody,
    material_yield: Option<f64>,
) -> Result<Hardening, String> {
    if !plastic.curve.is_empty() {
        return Ok(Hardening::Curve(plastic.curve.clone()));
    }
    let Some(tangent_modulus) = plastic.tangent_modulus else {
        return Err(NO_LAW.to_owned());
    };
    let yield_strength = plastic.yield_strength.or(material_yield).ok_or_else(|| {
        "plasticity needs a yield strength: the material gives none and the study none either"
            .to_owned()
    })?;
    Ok(Hardening::Bilinear {
        yield_strength,
        tangent_modulus,
    })
}

/// How many times the elastic strain of its stress a curve's first strain is
/// at least when the curve is taken to be in percent (mitcad#6794). In percent
/// it is 100 times or more (the curve starts at yield, so its strain is the
/// elastic one or larger); half of that leaves room for a Young's modulus that
/// is not the tested one's. As a fraction it is a few times.
const PERCENT_STRAINS: f64 = 50.0;

/// Whether the strains of `plastic`'s stress–strain curve look like percent:
/// its first point's lies far beyond the elastic strain its stress gives in a
/// material of Young's modulus `youngs`. The solve reads them as fractions,
/// and a curve of a hundred times the strains hardens a hundred times less.
/// `plastic` is as the solve reads it ([`PlasticBody::with_material_curve`]).
pub fn curve_looks_like_percent(plastic: &PlasticBody, youngs: Option<f64>) -> bool {
    match (plastic.curve.first(), youngs) {
        (Some([strain, stress]), Some(youngs)) => {
            *stress > 0.0 && youngs > 0.0 && *strain >= PERCENT_STRAINS * stress / youngs
        }
        _ => false,
    }
}

/// Each of the problem's bodies' hardening, in the study's order of bodies
/// (the problem's): none for an elastic body. `study` is as the solve
/// reads it: the document gives each plastic body that takes its
/// material's law that material's curve first (mitcad#3354,
/// `Document::simulation_study_with_laws`).
pub fn hardening(
    study: &SimulationStudy,
    problem: &StaticProblem,
) -> Result<Vec<Option<Hardening>>, String> {
    if study.nonlinear.plastic.is_empty() {
        return Ok(Vec::new());
    }
    study
        .bodies
        .iter()
        .zip(&problem.bodies)
        .map(|(body, setup)| {
            let Some(plastic) = study.nonlinear.plastic_of(body.body) else {
                return Ok(None);
            };
            let material = &problem.materials[setup.material];
            hardening_of(plastic, material.yield_strength)
                .map(Some)
                .map_err(|e| format!("body {}: {e}", setup.name))
        })
        .collect()
}

/// Solves a nonlinear study's problem.
pub fn solve(
    study: &SimulationStudy,
    problem: &StaticProblem,
    solver: &SolverSettings,
    control: &Control,
) -> Result<NonlinearSolution, String> {
    if study.kind != StudyKind::Nonlinear {
        return Err(format!("{} is not a nonlinear study", study.name));
    }
    let settings = study.nonlinear.solver_settings(study)?;
    let hardening = hardening(study, problem)?;
    let laws = BodyLaws {
        hardening: &hardening,
        rubber: &study.nonlinear.rubber,
    };
    mitcad_fea::solve_nonlinear_laws(problem, &laws, &settings, solver, control)
        .map_err(|e| solve_error(e, SizedBy::Elements))
}

/// What keeps a nonlinear study from being solved besides its bodies and
/// entities, in words: no supports, nothing that loads it (a load or a
/// prescribed displacement).
pub fn problems(study: &SimulationStudy) -> Vec<String> {
    let mut problems = Vec::new();
    if study.kind != StudyKind::Nonlinear {
        return problems;
    }
    if study.supports.is_empty() {
        problems.push("the study has no supports".to_owned());
    }
    let displaced = study
        .supports
        .iter()
        .any(|s| matches!(s.kind, SupportSpec::Displacement { .. }));
    if study.loads.is_empty() && !displaced {
        problems.push("the study has no loads and no prescribed displacement".to_owned());
    }
    problems
}
