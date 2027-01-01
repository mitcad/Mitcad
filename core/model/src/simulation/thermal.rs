// SPDX-License-Identifier: MIT
//! Thermal and thermal stress studies (mitcad#3277, mitcad#1335 section 9):
//! the thermal conditions a thermal study holds, the temperatures a
//! thermal stress study expands its bodies by, their checks, and their
//! solve through `mitcad-fea` on the study's meshed bodies.
//!
//! Values are in the model's units: temperatures in °C, a heat flux in
//! W/m², heat generation in W/m³, the convection coefficient in
//! W/(m²·K), the conductivity in W/(m·K) and the expansion in µm/(m·°C)
//! (the materials'). The solver works in millimetres and milliwatts
//! (`mitcad_fea::thermal`); the results keep its units and the queries
//! give W/m² and W (`SOLVER_FLUX_TO_W_M2`, `SOLVER_HEAT_TO_W`).

use serde::{Deserialize, Serialize};

use mitcad_fea::store::StoredResults;
use mitcad_fea::{
    Control, Mesh, SolverSettings, StaticProblem, StaticSolution, ThermalCondition, ThermalKind,
    ThermalMaterial, ThermalProblem, ThermalSolution, ThermalStrain, curved_temperature_stress,
    solve_static_with_temperature,
};

use super::contacts::{StudyContact, solved_rows, solver_contacts_of};
use super::problem::{
    BodyInput, JoinedMeshes, SizedBy, join_bodies, solve_error, solver_settings, static_problem,
};
use super::{Entities, SimulationStudy, StudyKind};
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;

/// Absolute zero, °C.
pub const ABSOLUTE_ZERO: f64 = -273.15;
/// The reference temperature a thermal stress study takes unless it says
/// another (°C).
pub const DEFAULT_REFERENCE: f64 = 20.0;
/// A heat flux in W/m² is this many mW/mm².
const W_M2_TO_SOLVER: f64 = 1e-3;
/// Heat generation in W/m³ is this many mW/mm³.
const W_M3_TO_SOLVER: f64 = 1e-6;
/// The solver's heat flux (mW/mm²) in W/m².
pub const SOLVER_FLUX_TO_W_M2: f64 = 1e3;
/// The solver's heat (mW) in W.
pub const SOLVER_HEAT_TO_W: f64 = 1e-3;

/// A thermal condition of a thermal study.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyThermal {
    pub name: String,
    #[serde(flatten)]
    pub at: Entities,
    /// The bodies a heat generation acts in, each in every placement the
    /// study has it in (mitcad#3896); none: every body of the study.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<BodyUid>,
    /// Its factor over time in a study over time (mitcad#6152): rows of a
    /// time (s) and a factor, linear between them; two rows of one time are
    /// a jump. None: constant. See [`super::transient`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub time_table: Vec<[f64; 2]>,
    #[serde(flatten)]
    pub kind: ThermalSpec,
}

/// What a thermal condition does (°C, W/m², W/m³, W/(m²·K)).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ThermalSpec {
    /// Faces, edges or vertices held at a temperature.
    Temperature { temperature: f64 },
    /// A heat flux into the bodies through faces (negative: out).
    HeatFlux { flux: f64 },
    /// Heat generated in bodies, per volume.
    HeatGeneration { power: f64 },
    /// Convection from faces to a fluid at `ambient`.
    Convection { coefficient: f64, ambient: f64 },
    /// Radiation from faces to surroundings at `ambient`.
    Radiation { emissivity: f64, ambient: f64 },
}

impl ThermalSpec {
    /// Its type's name in the file form.
    pub fn type_name(&self) -> &'static str {
        match self {
            ThermalSpec::Temperature { .. } => "temperature",
            ThermalSpec::HeatFlux { .. } => "heat_flux",
            ThermalSpec::HeatGeneration { .. } => "heat_generation",
            ThermalSpec::Convection { .. } => "convection",
            ThermalSpec::Radiation { .. } => "radiation",
        }
    }
}

fn default_reference() -> f64 {
    DEFAULT_REFERENCE
}

/// The temperatures of a thermal stress study: a thermal study's, solved
/// again on this study's mesh, or one temperature for every body; and the
/// temperature at which the bodies are free of thermal strain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyTemperatures {
    /// The thermal study whose conditions give the temperatures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub study: Option<String>,
    /// The time (s) whose temperatures it takes when that study goes over
    /// time (mitcad#6152); none: its end time's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    /// One temperature for every body (°C), when no study gives them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uniform: Option<f64>,
    /// The strain-free temperature (°C).
    #[serde(default = "default_reference")]
    pub reference: f64,
}

fn above_absolute_zero(value: f64) -> bool {
    value.is_finite() && value > ABSOLUTE_ZERO
}

/// Why a study's thermal parts cannot be kept, if they cannot: what its
/// kind takes and each thermal condition's values (`name` is the study's).
pub fn check_thermal_parts(study: &SimulationStudy) -> Result<(), String> {
    let name = &study.name;
    let thermal_kind = study.kind == StudyKind::Thermal;
    if !thermal_kind && !study.thermal.is_empty() {
        return Err(format!(
            "{name}: only a thermal study takes thermal conditions"
        ));
    }
    if thermal_kind
        && (!study.supports.is_empty() || !study.loads.is_empty() || !study.load_cases.is_empty())
    {
        return Err(format!(
            "{name}: a thermal study takes no supports, loads or load cases"
        ));
    }
    match (&study.temperatures, study.kind == StudyKind::ThermalStress) {
        (Some(_), false) => {
            return Err(format!(
                "{name}: only a thermal stress study takes temperatures"
            ));
        }
        (None, true) => {
            return Err(format!(
                "{name}: a thermal stress study needs its temperatures: a thermal study's or one for every body"
            ));
        }
        (Some(temperatures), true) => {
            match (&temperatures.study, temperatures.uniform) {
                (Some(source), None) => {
                    if source.trim().is_empty() {
                        return Err(format!("{name}: the temperatures' study has no name"));
                    }
                    if *source == study.name {
                        return Err(format!(
                            "{name}: a study cannot take the temperatures of itself"
                        ));
                    }
                }
                (None, Some(uniform)) => {
                    if !above_absolute_zero(uniform) {
                        return Err(format!(
                            "{name}: the temperature must be above absolute zero"
                        ));
                    }
                }
                _ => {
                    return Err(format!(
                        "{name}: the temperatures come either from a thermal study or are one for every body"
                    ));
                }
            }
            if !above_absolute_zero(temperatures.reference) {
                return Err(format!(
                    "{name}: the reference temperature must be above absolute zero"
                ));
            }
        }
        (None, false) => {}
    }
    for (i, condition) in study.thermal.iter().enumerate() {
        let label = &condition.name;
        if label.trim().is_empty() {
            return Err(format!("{name}: a thermal condition needs a name"));
        }
        if study.thermal[..i].iter().any(|c| c.name == *label) {
            return Err(format!(
                "{name}: thermal condition {label} is listed more than once"
            ));
        }
        let in_words = |e: &str| format!("{name}: {label}: {e}");
        let faces_only = condition.at.edges.is_empty() && condition.at.vertices.is_empty();
        // Heat generation acts in bodies; convection and radiation also
        // take whole bodies, each all its outer faces (mitcad#5947).
        let takes_bodies = matches!(
            condition.kind,
            ThermalSpec::HeatGeneration { .. }
                | ThermalSpec::Convection { .. }
                | ThermalSpec::Radiation { .. }
        );
        if !takes_bodies && !condition.bodies.is_empty() {
            return Err(in_words(
                "only a heat generation, a convection or a radiation names bodies",
            ));
        }
        for (j, body) in condition.bodies.iter().enumerate() {
            if condition.bodies[..j].contains(body) {
                return Err(in_words("it names a body twice"));
            }
            if !study.bodies.iter().any(|b| b.body == *body) {
                return Err(in_words("it names a body that is not in the study"));
            }
        }
        let needs_faces = || {
            if condition.at.faces.is_empty() || !faces_only {
                Err(in_words("it takes faces only"))
            } else {
                Ok(())
            }
        };
        let needs_faces_or_bodies = || {
            if !faces_only {
                Err(in_words("it takes faces or bodies only"))
            } else if condition.at.faces.is_empty() && condition.bodies.is_empty() {
                Err(in_words("it names no face or body"))
            } else {
                Ok(())
            }
        };
        match &condition.kind {
            ThermalSpec::Temperature { temperature } => {
                if condition.at.is_empty() {
                    return Err(in_words("it names no face, edge or vertex"));
                }
                if !above_absolute_zero(*temperature) {
                    return Err(in_words("its temperature must be above absolute zero"));
                }
            }
            ThermalSpec::HeatFlux { flux } => {
                needs_faces()?;
                if !flux.is_finite() {
                    return Err(in_words("its heat flux is not a number"));
                }
            }
            ThermalSpec::HeatGeneration { power } => {
                if !condition.at.is_empty() {
                    return Err(in_words("heat generation acts in bodies, not on faces"));
                }
                if !power.is_finite() {
                    return Err(in_words("its heat generation is not a number"));
                }
            }
            ThermalSpec::Convection {
                coefficient,
                ambient,
            } => {
                needs_faces_or_bodies()?;
                if !(coefficient.is_finite() && *coefficient > 0.0) {
                    return Err(in_words("its convection coefficient must be positive"));
                }
                if !above_absolute_zero(*ambient) {
                    return Err(in_words(
                        "its ambient temperature must be above absolute zero",
                    ));
                }
            }
            ThermalSpec::Radiation {
                emissivity,
                ambient,
            } => {
                needs_faces_or_bodies()?;
                if !(emissivity.is_finite() && *emissivity > 0.0 && *emissivity <= 1.0) {
                    return Err(in_words("its emissivity must be above 0 and at most 1"));
                }
                // Surroundings at absolute zero (space) radiate nothing
                // back (mitcad#3332).
                if !(ambient.is_finite() && *ambient >= ABSOLUTE_ZERO) {
                    return Err(in_words(
                        "its ambient temperature must not be below absolute zero",
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Whether a condition fixes the temperature of what it touches (so that
/// a study with one has its temperatures determined).
pub fn determines_temperature(condition: &StudyThermal) -> bool {
    !matches!(
        condition.kind,
        ThermalSpec::HeatFlux { .. } | ThermalSpec::HeatGeneration { .. }
    )
}

/// A design material's conductivity as the solver reads it (W/(m·K) is
/// the solver's mW/(mm·K)).
pub fn thermal_material(material: &crate::material::Material) -> ThermalMaterial {
    ThermalMaterial {
        name: material.name.clone(),
        conductivity: material.properties.thermal_conductivity,
    }
}

/// A design material's coefficient of thermal expansion per °C, or why
/// there is none.
pub fn expansion_of(material: &crate::material::Material) -> Result<f64, String> {
    match material.properties.thermal_expansion {
        Some(value) if value.is_finite() => Ok(value * 1e-6),
        Some(_) => Err(format!(
            "the coefficient of thermal expansion of {} is not a number",
            material.name
        )),
        None => Err(format!(
            "coefficient of thermal expansion not given for {}",
            material.name
        )),
    }
}

/// What a thermal or thermal stress study's solve takes besides its meshed
/// bodies, each list in the study's order of bodies.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ThermalInputs {
    /// Each body's uid (the heat generation's bodies name them).
    pub bodies: Vec<BodyUid>,
    /// Each body's conductivity: the study's materials, or for a thermal
    /// stress study its temperatures' study's.
    pub materials: Vec<ThermalMaterial>,
    /// Each body's coefficient of thermal expansion per °C (thermal
    /// stress).
    pub expansion: Vec<Option<f64>>,
    /// The thermal conditions solved for the temperatures: a thermal
    /// study's own, or a thermal stress study's temperatures' study's.
    pub conditions: Vec<StudyThermal>,
    /// The contacts the heat crosses between the bodies (mitcad#3332),
    /// from the same study as the conditions, with their conductances.
    pub contacts: Vec<StudyContact>,
    /// That study's contact tolerance (mm), for the rows without their
    /// own.
    pub contact_tolerance: f64,
    /// What a study over time takes besides (mitcad#6152); none: steady.
    pub transient: Option<super::transient::TransientInputs>,
}

/// The heat conduction of `conditions` on the joined meshes.
pub fn thermal_problem(
    joined: &JoinedMeshes,
    inputs: &ThermalInputs,
) -> Result<ThermalProblem, String> {
    let mut conditions = Vec::with_capacity(inputs.conditions.len());
    for condition in &inputs.conditions {
        let owner = condition.name.clone();
        let picked = joined.selection(&owner, &condition.at)?;
        // The condition's bodies by their places in the study, each in every
        // placement the study has it in (mitcad#3896).
        let named_bodies = || -> Result<Vec<usize>, String> {
            let mut indices = Vec::new();
            for body in &condition.bodies {
                let before = indices.len();
                indices.extend(
                    inputs
                        .bodies
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| *b == body)
                        .map(|(index, _)| index),
                );
                if indices.len() == before {
                    return Err(format!("{owner} names a body that is not in the study"));
                }
            }
            Ok(indices)
        };
        // A convection's or radiation's faces: those named and every outer
        // face of the bodies named (mitcad#5947), each once.
        let faces_and_bodies = || -> Result<Vec<u32>, String> {
            let mut faces = picked.faces.clone();
            for face in joined.body_faces(&named_bodies()?) {
                if !faces.contains(&face) {
                    faces.push(face);
                }
            }
            Ok(faces)
        };
        let kind = match &condition.kind {
            ThermalSpec::Temperature { temperature } => ThermalKind::Temperature {
                selection: picked,
                temperature: *temperature,
            },
            ThermalSpec::HeatFlux { flux } => ThermalKind::HeatFlux {
                faces: picked.faces,
                flux: flux * W_M2_TO_SOLVER,
            },
            ThermalSpec::HeatGeneration { power } => {
                // A body the study has in more than one placement is heated
                // in each (mitcad#3896).
                let bodies = if condition.bodies.is_empty() {
                    (0..inputs.bodies.len()).collect()
                } else {
                    named_bodies()?
                };
                ThermalKind::HeatGeneration {
                    bodies,
                    power: power * W_M3_TO_SOLVER,
                }
            }
            ThermalSpec::Convection {
                coefficient,
                ambient,
            } => ThermalKind::Convection {
                faces: faces_and_bodies()?,
                coefficient: coefficient * W_M2_TO_SOLVER,
                ambient: *ambient,
            },
            ThermalSpec::Radiation {
                emissivity,
                ambient,
            } => ThermalKind::Radiation {
                faces: faces_and_bodies()?,
                emissivity: *emissivity,
                ambient: *ambient,
            },
        };
        conditions.push(ThermalCondition { name: owner, kind });
    }
    // Bonded contacts conduct (mitcad#3332).
    let contacts = solver_contacts_of(
        &inputs.contacts,
        inputs.contact_tolerance,
        |owner, at| joined.selection(owner, at).map(|picked| picked.faces),
        // Refused by the check: no body touches itself in a thermal study.
        |_| Vec::new(),
    )?;
    Ok(ThermalProblem {
        mesh: joined.mesh.clone(),
        bodies: joined.bodies.clone(),
        materials: inputs.materials.clone(),
        conditions,
        contacts,
        ..ThermalProblem::default()
    })
}

/// The share of the largest stress above which the part of it that single
/// elements cannot answer ([`curved_temperature_stress`]) is said: about
/// 0.39 with two elements through a heated plate, whose stress is then 4 to
/// 10 % low, 0.17 with three.
const COARSE_SHARE: f64 = 0.2;
/// A stress below this (MPa) is not worth a word.
const LEAST_STRESS: f64 = 0.01;

/// Whether a thermal stress is read on elements too large for the curve of
/// its temperatures (mitcad#sim-mend-mesh): the stress left out against the
/// largest one of the least stressed load case, when it is over
/// [`COARSE_SHARE`]. `mesh` is the one the solution is on. With `bolts` the
/// solution's first case is their preload, which has no temperatures: it is
/// left out.
pub(super) fn coarse_for_heat(
    problem: &StaticProblem,
    strain: &ThermalStrain,
    mesh: &Mesh,
    solution: &StaticSolution,
    bolts: bool,
) -> Option<f64> {
    let out = curved_temperature_stress(problem, strain).ok()?;
    let largest = solution
        .cases
        .iter()
        .skip(usize::from(bolts))
        .map(|case| case.max_von_mises(mesh).1)
        .min_by(f64::total_cmp)?;
    (out > LEAST_STRESS && out > COARSE_SHARE * largest).then(|| out / largest.max(LEAST_STRESS))
}

/// The mesh's information with that share, as `coarse_for_heat`.
pub(super) fn with_coarse_for_heat(mesh_info: String, share: Option<f64>) -> String {
    let Some(share) = share else {
        return mesh_info;
    };
    let mut info = serde_json::from_str::<serde_json::Value>(&mesh_info)
        .ok()
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    info["coarse_for_heat"] = serde_json::json!(share);
    info.to_string()
}

/// What expands a thermal stress study's bodies on these meshes: its
/// temperatures, a thermal study's solved on them (given with them) or one
/// for every body, their reference and the materials' expansion.
pub(super) fn thermal_strain(
    study: &SimulationStudy,
    joined: &JoinedMeshes,
    inputs: &ThermalInputs,
    settings: &SolverSettings,
    control: &Control,
) -> Result<(ThermalStrain, Option<ThermalSolution>), String> {
    let temperatures = study.temperatures.as_ref().ok_or_else(|| {
        "a thermal stress study needs its temperatures: a thermal study's or one for every body"
            .to_owned()
    })?;
    let (temperature, thermal) = match temperatures.uniform {
        Some(uniform) => (vec![uniform; joined.mesh.nodes.len()], None),
        None => {
            let (mut solution, _) = super::transient::solve_heat(joined, inputs, settings, control)
                .map_err(|e| format!("the temperatures: {e}"))?;
            // Over time (mitcad#6152) the last time solved is the one
            // chosen; the ones before it are the thermal study's to show.
            // Cancelled on the way there it has no temperatures to give.
            if solution.transient.take().is_some_and(|t| !t.completed) {
                return Err(mitcad_fea::FeaError::Cancelled.to_string());
            }
            (solution.temperature.clone(), Some(solution))
        }
    };
    let expansion = inputs
        .expansion
        .iter()
        .zip(&joined.materials)
        .map(|(alpha, material)| {
            alpha.ok_or_else(|| {
                format!(
                    "coefficient of thermal expansion not given for {}",
                    material.name
                )
            })
        })
        .collect::<Result<Vec<f64>, String>>()?;
    Ok((
        ThermalStrain {
            temperature,
            reference: temperatures.reference,
            expansion,
        },
        thermal,
    ))
}

/// Solves a thermal or thermal stress study whose bodies are meshed: the
/// results under `key`.
pub fn solve_thermal_meshed(
    study: &SimulationStudy,
    key: String,
    bodies: Vec<BodyInput>,
    mesh_info: String,
    inputs: &ThermalInputs,
    control: &Control,
) -> Result<StoredResults, String> {
    let names: Vec<String> = bodies.iter().map(|body| body.name.clone()).collect();
    if inputs.bodies.len() != bodies.len()
        || inputs.materials.len() != bodies.len()
        || inputs.expansion.len() != bodies.len()
    {
        return Err("the thermal inputs are not of the study's bodies".to_owned());
    }
    let settings = solver_settings(study);
    let joined = join_bodies(bodies)?;
    match study.kind {
        StudyKind::Thermal => {
            // Steady, or over time (mitcad#6152).
            let (solution, problem) =
                super::transient::solve_heat(&joined, inputs, &settings, control)?;
            Ok(StoredResults {
                key,
                mesh: problem.mesh,
                bodies: names,
                mesh_info,
                solution: StaticSolution {
                    cases: Vec::new(),
                    method: solution.method,
                    dofs: solution.dofs,
                    memory: solution.memory,
                    device: solution.device.clone(),
                    gpu_full: solution.gpu_full.clone(),
                },
                eigen: None,
                thermal: Some(solution),
                nonlinear: None,
                contact: None,
                structural: None,
                topology: None,
                printed: None,
                vibration: None,
                impact: None,
            })
        }
        StudyKind::ThermalStress => {
            let (strain, thermal) = thermal_strain(study, &joined, inputs, &settings, control)?;
            let mesh = joined.mesh.clone();
            if super::bolts::needs_contact_analysis(study) {
                // Contacts that open and slide, bolts (mitcad#3278): the
                // section's copies of nodes take their nodes' temperatures.
                let (problem, bolts) = super::problem::static_problem_with_bolts(study, joined)?;
                let solved = mitcad_fea::solve_contact_static(
                    &problem,
                    &bolts,
                    Some(&strain),
                    &super::bolts::contact_settings(study),
                    &settings,
                    control,
                )
                .map_err(|e| solve_error(e, SizedBy::Elements))?;
                let thermal = thermal.map(|mut heat| {
                    for &(node, copy) in &solved.copies {
                        if heat.temperature.len() == copy {
                            let value = heat.temperature[node];
                            heat.temperature.push(value);
                        }
                    }
                    heat
                });
                let coarse = coarse_for_heat(
                    &problem,
                    &strain,
                    &solved.mesh,
                    &solved.solution,
                    !bolts.is_empty(),
                );
                return Ok(StoredResults {
                    key,
                    mesh: solved.mesh,
                    bodies: names,
                    mesh_info: with_coarse_for_heat(mesh_info, coarse),
                    solution: solved.solution,
                    eigen: None,
                    thermal,
                    nonlinear: None,
                    contact: Some(solved.contact),
                    structural: None,
                    topology: None,
                    printed: None,
                    vibration: None,
                    impact: None,
                });
            }
            let problem = static_problem(study, joined)?;
            let solution = solve_static_with_temperature(&problem, &strain, &settings, control)
                .map_err(|e| solve_error(e, SizedBy::Elements))?;
            let coarse = coarse_for_heat(&problem, &strain, &mesh, &solution, false);
            Ok(StoredResults {
                key,
                mesh,
                bodies: names,
                mesh_info: with_coarse_for_heat(mesh_info, coarse),
                solution,
                eigen: None,
                thermal,
                nonlinear: None,
                contact: None,
                structural: None,
                topology: None,
                printed: None,
                vibration: None,
                impact: None,
            })
        }
        _ => Err("only a thermal or thermal stress study solves heat".to_owned()),
    }
}

/// A thermal or thermal stress study's results key: the study's own
/// (`base`, of its definition, its bodies' shapes and elastic values) with
/// each body's conductivity and expansion, and the key of the thermal
/// study its temperatures come from.
pub fn thermal_key(base: &str, inputs: &ThermalInputs, source: Option<&str>) -> String {
    let mut fingerprint = Fingerprint::new("thermal simulation study");
    fingerprint.str(base);
    fingerprint.u64(inputs.materials.len() as u64);
    for (material, expansion) in inputs.materials.iter().zip(&inputs.expansion) {
        fingerprint.str(&material.name);
        for value in [material.conductivity, *expansion] {
            match value {
                Some(v) => fingerprint.u8(1).bytes(&v.to_bits().to_le_bytes()),
                None => fingerprint.u8(0),
            };
        }
    }
    let definition =
        serde_json::to_string(&inputs.conditions).expect("thermal conditions always serialize");
    fingerprint.str(&definition);
    let contacts =
        serde_json::to_string(&solved_rows(&inputs.contacts)).expect("contacts always serialize");
    fingerprint.str(&contacts);
    fingerprint.bytes(&inputs.contact_tolerance.to_bits().to_le_bytes());
    match source {
        Some(key) => fingerprint.u8(1).str(key),
        None => fingerprint.u8(0),
    };
    format!("{:032x}", fingerprint.finish())
}

#[cfg(test)]
#[path = "thermal_tests.rs"]
mod tests;
