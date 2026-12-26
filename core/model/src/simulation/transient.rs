// SPDX-License-Identifier: MIT
//! Thermal studies over time (mitcad#6152): how the bodies warm up and cool
//! down. The study's settings (`"over_time"` in the file form: the end
//! time, the time step and the starting temperature), its conditions'
//! tables of time and factor, what the solve takes for them, and the solve
//! through [`mitcad_fea::solve_transient`].
//!
//! A thermal study without `"over_time"` is steady, as before; its
//! conditions' tables, if it has any from a time it was not, are not read.
//! Times are in seconds, temperatures in °C.

use serde::{Deserialize, Serialize};

use mitcad_fea::store::StoredResults;
use mitcad_fea::{
    Control, SolverSettings, ThermalProblem, ThermalSolution, TimeTable, TransientProblem,
    TransientSettings, solve_thermal, solve_transient,
};

use super::problem::{JoinedMeshes, SizedBy, solve_error};
use super::thermal::{ABSOLUTE_ZERO, StudyThermal, ThermalInputs, ThermalSpec, thermal_problem};
use super::{SimulationStudy, StudyKind};
use crate::fingerprint::Fingerprint;
use crate::material::Material;

/// The starting temperature of a study that gives none (°C).
pub const DEFAULT_START: f64 = 20.0;
/// The longest end time (s): some three thousand years.
pub const MAX_END: f64 = 1e11;
/// The most rows of a condition's table.
pub const MAX_TABLE_ROWS: usize = 1000;
/// A density of 1 g/cm³ with a specific heat of 1 J/(kg·K) is this much
/// heat per volume and degree for the solver, mJ/(mm³·K).
const CAPACITY_TO_SOLVER: f64 = 1e-3;

/// How long a thermal study over time runs, in which steps and from which
/// temperature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyOverTime {
    /// The end time (s).
    pub end: f64,
    /// A fixed time step (s); none: chosen by the error estimate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// The temperature every body starts from (°C); none: 20, or the
    /// starting study's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    /// The steady thermal study whose temperatures the bodies start from
    /// instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_study: Option<String>,
}

/// Whether the study is a thermal one over time.
pub fn over_time(study: &SimulationStudy) -> Option<&StudyOverTime> {
    study
        .over_time
        .as_ref()
        .filter(|_| study.kind == StudyKind::Thermal)
}

/// Why a study's settings and tables over time cannot be kept, if they
/// cannot.
pub fn check(study: &SimulationStudy) -> Result<(), String> {
    let name = &study.name;
    for condition in &study.thermal {
        check_table(condition).map_err(|e| format!("{name}: {}: {e}", condition.name))?;
    }
    if let Some(time) = study.temperatures.as_ref().and_then(|t| t.time) {
        if !(time.is_finite() && time > 0.0) {
            return Err(format!("{name}: the temperatures' time must be above 0"));
        }
        if study
            .temperatures
            .as_ref()
            .is_some_and(|t| t.study.is_none())
        {
            return Err(format!(
                "{name}: one temperature for every body has no time; take a thermal study's temperatures"
            ));
        }
    }
    let Some(settings) = &study.over_time else {
        return Ok(());
    };
    if study.kind != StudyKind::Thermal {
        return Err(format!("{name}: only a thermal study goes over time"));
    }
    if !(settings.end.is_finite() && settings.end > 0.0) {
        return Err(format!("{name}: the end time must be above 0"));
    }
    if settings.end > MAX_END {
        return Err(format!("{name}: the end time is too long"));
    }
    if let Some(step) = settings.step {
        if !(step.is_finite() && step > 0.0) {
            return Err(format!("{name}: the time step must be above 0"));
        }
        if settings.end / step > mitcad_fea::transient::MAX_STEPS {
            return Err(format!(
                "{name}: the time step is too short for the end time: at most a million steps"
            ));
        }
    }
    match (settings.start, &settings.start_study) {
        (Some(_), Some(_)) => {
            return Err(format!(
                "{name}: the bodies start either from one temperature or from a thermal study's"
            ));
        }
        (Some(start), None) if !(start.is_finite() && start > ABSOLUTE_ZERO) => {
            return Err(format!(
                "{name}: the starting temperature must be above absolute zero"
            ));
        }
        (None, Some(source)) => {
            if source.trim().is_empty() {
                return Err(format!("{name}: the starting study has no name"));
            }
            if *source == study.name {
                return Err(format!("{name}: a study cannot start from its own result"));
            }
        }
        _ => {}
    }
    Ok(())
}

/// A condition's rows of time and factor.
fn check_table(condition: &StudyThermal) -> Result<(), String> {
    let rows = &condition.time_table;
    if rows.len() > MAX_TABLE_ROWS {
        return Err(format!(
            "its table over time has more than {MAX_TABLE_ROWS} rows"
        ));
    }
    if rows
        .iter()
        .flatten()
        .any(|value| !(value.is_finite() && *value >= 0.0))
    {
        return Err("the times and factors of its table must be numbers from 0 up".to_owned());
    }
    if rows.windows(2).any(|pair| pair[1][0] < pair[0][0]) {
        return Err("the times of its table must rise".to_owned());
    }
    let most = rows.iter().map(|row| row[1]).fold(0.0, f64::max);
    if let ThermalSpec::Radiation { emissivity, .. } = condition.kind
        && emissivity * most > 1.0
    {
        return Err("its emissivity times its largest factor must be at most 1".to_owned());
    }
    Ok(())
}

/// A design material's heat capacity per volume in the solver's units, or
/// what it lacks for one.
pub fn heat_capacity(material: &Material) -> Result<f64, String> {
    if !(material.density.is_finite() && material.density > 0.0) {
        return Err(format!("density not given for {}", material.name));
    }
    match material.properties.specific_heat {
        Some(c) if c.is_finite() && c > 0.0 => Ok(material.density * c * CAPACITY_TO_SOLVER),
        Some(_) => Err(format!(
            "the specific heat of {} must be positive",
            material.name
        )),
        None => Err(format!("specific heat not given for {}", material.name)),
    }
}

/// What a solve over time takes besides the heat conduction's own inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct TransientInputs {
    pub settings: StudyOverTime,
    /// Each body's heat capacity per volume (mJ/(mm³·K)), in the study's
    /// order.
    pub capacity: Vec<Option<f64>>,
    /// The starting study's heat conduction on these bodies.
    pub start: Option<Box<ThermalInputs>>,
    /// The time a thermal stress study takes the temperatures of; none: the
    /// end's.
    pub until: Option<f64>,
}

/// The heat conduction of a thermal study, or of a thermal stress study's
/// temperatures' study, solved: steady, or over time to its end.
pub fn solve_heat(
    joined: &JoinedMeshes,
    inputs: &ThermalInputs,
    settings: &SolverSettings,
    control: &Control,
) -> Result<(ThermalSolution, ThermalProblem), String> {
    let thermal = thermal_problem(joined, inputs)?;
    let Some(over_time) = &inputs.transient else {
        let solution = solve_thermal(&thermal, settings, control)
            .map_err(|e| solve_error(e, SizedBy::Elements))?;
        return Ok((solution, thermal));
    };
    let start = match &over_time.start {
        Some(source) => {
            let steady = thermal_problem(joined, source)
                .map_err(|e| format!("the starting temperatures: {e}"))?;
            solve_thermal(&steady, settings, control)
                .map_err(|e| {
                    let why = solve_error(e, SizedBy::Elements);
                    format!("the starting temperatures: {why}")
                })?
                .temperature
        }
        None => {
            let start = over_time.settings.start.unwrap_or(DEFAULT_START);
            vec![start; thermal.mesh.nodes.len()]
        }
    };
    let tables = inputs
        .conditions
        .iter()
        .map(|condition| {
            (!condition.time_table.is_empty()).then(|| TimeTable {
                rows: condition.time_table.iter().map(|r| (r[0], r[1])).collect(),
            })
        })
        .collect();
    let problem = TransientProblem {
        thermal,
        capacity: over_time.capacity.clone(),
        start,
        tables,
        settings: TransientSettings {
            end: over_time.until.unwrap_or(over_time.settings.end),
            step: over_time.settings.step,
            ..TransientSettings::default()
        },
    };
    let solution = solve_transient(&problem, settings, control)
        .map_err(|e| solve_error(e, SizedBy::Elements))?;
    Ok((solution, problem.thermal))
}

/// Whether results are a study over time cancelled before its end: they are
/// shown as they are, and Solve solves again.
pub fn over_time_stopped(results: &StoredResults) -> bool {
    results
        .thermal
        .as_ref()
        .and_then(|thermal| thermal.transient.as_ref())
        .is_some_and(|transient| !transient.completed)
}

/// The results key of a study over time: the thermal study's own (`base`,
/// whose definition holds the settings and the tables) with the bodies'
/// heat capacities and the key of the study it starts from.
pub fn over_time_key(base: &str, inputs: &TransientInputs, start: Option<&str>) -> String {
    let mut fingerprint = Fingerprint::new("thermal study over time");
    fingerprint.str(base);
    fingerprint.u64(inputs.capacity.len() as u64);
    for capacity in &inputs.capacity {
        match capacity {
            Some(value) => fingerprint.u8(1).bytes(&value.to_bits().to_le_bytes()),
            None => fingerprint.u8(0),
        };
    }
    match start {
        Some(key) => fingerprint.u8(1).str(key),
        None => fingerprint.u8(0),
    };
    format!("{:032x}", fingerprint.finish())
}

#[cfg(test)]
#[path = "transient_tests.rs"]
mod tests;
