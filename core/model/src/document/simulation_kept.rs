// SPDX-License-Identifier: MIT
//! Changing the design from a flow study and keeping its results
//! (mitcad#6123; the data in `crate::simulation::kept`): the design's
//! parameters a study lists, a change of them, a result kept under a name,
//! and a kept result's or a range's row's values put back into the design.
//!
//! A change of a parameter here is the ordinary parameter edit: the design
//! itself changes in one undo step and the study's results are then out of
//! date by their key. Values read off the model are never overwritten.

use std::sync::Arc;

use mitcad_flow::Ended;

use super::{Document, ModelError, invalid};
use crate::expr::{DEFAULT_DECIMALS, ParamId, ParamKind, Parameter};
use crate::expr::{format_value, value_to_expression};
use crate::kernel::Kernel;
use crate::simulation::kept::{self, KeptParameter, KeptResult, MAX_KEPT, Snapshot};
use crate::simulation::{SimulationStudy, StudyKind};

/// A flow study's present result.
#[derive(Debug, Clone, PartialEq)]
pub enum PresentResult {
    /// Not solved in this session, nor read from a results folder.
    None,
    /// An airflow that is being solved.
    Running,
    /// The design or the study changed since.
    OutOfDate,
    Current(Box<Snapshot>),
}

/// Where Use These Values takes a study's parameters' values from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptValues<'a> {
    /// A kept result by its name.
    Result(&'a str),
    /// A step of the study's last range, from 1.
    Step(usize),
}

/// What sets a parameter besides its own value: the names its expression
/// uses and the table columns it looks up. Empty for a plain value.
fn drivers(parameter: &Parameter) -> Vec<String> {
    let expression = parameter.expr();
    expression
        .references()
        .into_iter()
        .map(str::to_owned)
        .chain(
            expression
                .table_references()
                .into_iter()
                .map(|(table, column)| format!("{table}.{column}")),
        )
        .collect()
}

/// Whether two values of a parameter are the same but for rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

impl<K: Kernel> Document<K> {
    /// A study that lists parameters and compares results, by name; one of
    /// another kind is refused.
    pub(super) fn flow_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if !kept::compares(study.kind) {
            return Err(invalid(format!(
                "{name}: a study of this type does not list the design's parameters and keeps no results to compare"
            )));
        }
        Ok(study)
    }

    /// A parameter whose value can be set to a number. Refused in words: an
    /// unknown one, a text, a measured value, and one that an expression
    /// drives, with what drives it.
    pub(super) fn settable_parameter(
        &self,
        name: &str,
    ) -> Result<(ParamId, &Parameter), ModelError> {
        let parameters = self.parameters();
        let (id, parameter) = parameters
            .find(name)
            .and_then(|id| Some((id, parameters.get(id)?)))
            .ok_or_else(|| invalid(format!("there is no parameter {name}")))?;
        if parameter.kind() == ParamKind::Reference {
            return Err(invalid(format!(
                "{name} is measured on the design: change what it measures instead"
            )));
        }
        // A linked skeleton's is set in that design (mitcad#6566).
        if parameter.kind() == ParamKind::Linked {
            return Err(crate::parameters::ParameterError::Linked(name.to_owned()).into());
        }
        if parameter.is_text() {
            return Err(invalid(format!(
                "{name} is a text: a study's parameters are numbers"
            )));
        }
        let drivers = drivers(parameter);
        if !drivers.is_empty() {
            return Err(invalid(format!(
                "{name} is driven by the expression “{}”: change {} instead",
                parameter.expression(),
                drivers.join(", ")
            )));
        }
        Ok((id, parameter))
    }

    /// Why a study cannot change a parameter it lists, in words; None when
    /// it can.
    pub fn simulation_parameter_problem(&self, name: &str) -> Option<String> {
        self.settable_parameter(name).err().map(|e| e.to_string())
    }

    /// Sets parameters to values in millimeters, radians or plain numbers,
    /// all in one undo step `label`; values they have already are no
    /// command. With `exact` a value a limit would change is refused.
    /// Returns the parameters whose values changed.
    pub(super) fn put_parameter_values(
        &mut self,
        label: String,
        values: &[(String, f64)],
        exact: bool,
    ) -> Result<Vec<String>, ModelError> {
        let mut wanted = Vec::new();
        for (name, value) in values {
            let (id, parameter) = self.settable_parameter(name)?;
            if !value.is_finite() {
                return Err(invalid(format!("{name} needs a finite number")));
            }
            if parameter.value() != *value || parameter.unclamped() != *value {
                let unit = parameter.unit();
                wanted.push((id, name, *value, unit, value_to_expression(*value, unit)));
            }
        }
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        self.apply(|state| {
            let expressions: Vec<(ParamId, &str)> = wanted
                .iter()
                .map(|(id, _, _, _, text)| (*id, text.as_str()))
                .collect();
            let changed = state.parameters.set_expressions(&expressions)?;
            if exact {
                for (id, name, value, unit, text) in &wanted {
                    let now = state.parameters.value(*id).unwrap_or(f64::NAN);
                    if !same(now, *value) {
                        return Err(invalid(format!(
                            "{name} cannot be {text}: its limits make it {}",
                            format_value(now, *unit, DEFAULT_DECIMALS)
                        )));
                    }
                }
            }
            let names = changed
                .iter()
                .map(|id| state.parameters.name(*id))
                .collect::<Vec<_>>();
            Ok((label, names))
        })
    }

    /// One undo step that changes a flow study and recomputes nothing.
    pub(super) fn change_flow_study(
        &mut self,
        name: &str,
        label: String,
        change: impl FnOnce(&mut SimulationStudy),
    ) -> Result<(), ModelError> {
        let mut study = self.flow_study(name)?.clone();
        change(&mut study);
        self.check_study_itself(&study).map_err(invalid)?;
        self.apply_with(|state| {
            if let Some(own) = state
                .simulation
                .studies
                .iter_mut()
                .find(|own| own.name == name)
            {
                *own = study;
            }
            Ok((label, (), false))
        })
    }

    /// The parameters of the design a flow study lists, in their order, in
    /// place of those it has. Each must be one that can be set to a number;
    /// one the study has already may stay whatever became of it. One undo
    /// step, none when nothing changes.
    pub fn set_simulation_parameters(
        &mut self,
        study: &str,
        names: &[String],
    ) -> Result<(), ModelError> {
        let listed = &self.flow_study(study)?.parameters;
        if listed == names {
            return Ok(());
        }
        for name in names.iter().filter(|name| !listed.contains(name)) {
            self.settable_parameter(name)?;
        }
        self.change_flow_study(study, format!("Edit {study}"), |own| {
            own.parameters = names.to_vec();
        })
    }

    /// Changes parameters a flow study lists: the ordinary parameter edit,
    /// all in one undo step. Returns the parameters whose values changed.
    pub fn change_simulation_parameters(
        &mut self,
        study: &str,
        values: &[(String, f64)],
    ) -> Result<Vec<String>, ModelError> {
        let listed = &self.flow_study(study)?.parameters;
        for (name, _) in values {
            self.settable_parameter(name)?;
            if !listed.contains(name) {
                return Err(invalid(format!(
                    "{name} is not one of {study}'s parameters"
                )));
            }
        }
        let label = match values {
            [(name, _)] => format!("Change {name}"),
            _ => format!("Change Parameters of {study}"),
        };
        self.put_parameter_values(label, values, false)
    }

    /// The values the design has now of the parameters a study lists,
    /// without those it has no more.
    pub(super) fn simulation_parameter_values(
        &self,
        study: &SimulationStudy,
    ) -> Vec<KeptParameter> {
        let parameters = self.parameters();
        study
            .parameters
            .iter()
            .filter_map(|name| {
                let parameter = parameters.get(parameters.find(name)?)?;
                let value = parameter.value();
                Some(KeptParameter {
                    name: name.clone(),
                    value,
                    text: format_value(value, parameter.unit(), DEFAULT_DECIMALS),
                })
            })
            .collect()
    }

    /// A flow study's present result as it is kept and compared.
    pub fn present_simulation_result(&self, name: &str) -> Result<PresentResult, ModelError> {
        let study = self.flow_study(name)?;
        let key = self.simulation_key(name)?;
        let found = match study.kind {
            StudyKind::Propeller => self
                .propeller_results(name)
                .map(|r| (r.key == key).then(|| Snapshot::of(&*r))),
            StudyKind::Pump => self
                .pump_results(name)
                .map(|r| (r.key == key).then(|| Snapshot::of(&*r))),
            StudyKind::Aerodynamics => self
                .aerodynamics_results(name)
                .map(|r| (r.key == key).then(|| Snapshot::of(&*r))),
            StudyKind::Airflow => {
                let found = self.airflow_results(name);
                if found
                    .as_ref()
                    .is_some_and(|r| r.results.ended == Ended::Running)
                {
                    return Ok(PresentResult::Running);
                }
                found.map(|r| (r.key == key).then(|| Snapshot::of(&*r.results)))
            }
            // Box Response follows the design at once: it is never out of
            // date (mitcad#7998).
            StudyKind::Loudspeaker => self.loudspeaker_snapshot(study).map(Some),
            _ => None,
        };
        Ok(match found {
            None => PresentResult::None,
            Some(None) => PresentResult::OutOfDate,
            Some(Some(mut snapshot)) => {
                snapshot.parameters = self.simulation_parameter_values(study);
                snapshot.settings = kept::settings(study);
                PresentResult::Current(Box::new(snapshot))
            }
        })
    }

    /// Keep Result: the study's present result under a name (the next free
    /// `Result 1` when none is given) with the values of its parameters and
    /// its settings, saved with the design. Refused in words without a
    /// result, while it is solved and when it is out of date. One undo
    /// step; returns the name.
    pub fn keep_simulation_result(
        &mut self,
        study: &str,
        result: Option<&str>,
    ) -> Result<String, ModelError> {
        let own = self.flow_study(study)?;
        if own.kept_results.len() >= MAX_KEPT {
            return Err(invalid(format!(
                "{study}: a study keeps at most {MAX_KEPT} results"
            )));
        }
        let name = match result.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => name.to_owned(),
            None => own.next_result_name(),
        };
        let snapshot = match self.present_simulation_result(study)? {
            PresentResult::Current(snapshot) => *snapshot,
            PresentResult::None => {
                return Err(invalid(format!(
                    "{study} has no result to keep: solve it first"
                )));
            }
            PresentResult::Running => {
                return Err(invalid(format!(
                    "{study} is still being solved: keep its result when it is done"
                )));
            }
            PresentResult::OutOfDate => {
                return Err(invalid(format!(
                    "{study}'s result is out of date and cannot be kept: solve it again first"
                )));
            }
        };
        let kept = Arc::new(KeptResult {
            name: name.clone(),
            result: snapshot,
        });
        self.change_flow_study(study, format!("Keep {name}"), |own| {
            own.kept_results.push(kept);
        })?;
        Ok(name)
    }

    /// The place of a kept result in its study.
    fn kept_index(&self, study: &str, result: &str) -> Result<usize, ModelError> {
        self.flow_study(study)?
            .kept_results
            .iter()
            .position(|kept| kept.name == result)
            .ok_or_else(|| invalid(format!("{study} has no kept result {result}")))
    }

    /// Gives a kept result another name. One undo step, none when it has
    /// the name.
    pub fn rename_simulation_result(
        &mut self,
        study: &str,
        result: &str,
        new_name: &str,
    ) -> Result<(), ModelError> {
        let i = self.kept_index(study, result)?;
        let new_name = new_name.trim();
        if new_name == result {
            return Ok(());
        }
        let label = format!("Rename {result} to {new_name}");
        self.change_flow_study(study, label, |own| {
            new_name.clone_into(&mut Arc::make_mut(&mut own.kept_results[i]).name);
        })
    }

    /// Deletes a kept result. One undo step.
    pub fn delete_simulation_result(
        &mut self,
        study: &str,
        result: &str,
    ) -> Result<(), ModelError> {
        let i = self.kept_index(study, result)?;
        self.change_flow_study(study, format!("Delete {result}"), |own| {
            own.kept_results.remove(i);
        })
    }

    /// Use These Values: the parameters' values of a kept result, or of a
    /// step of the study's last range, put back into the design in one undo
    /// step. Refused in words where the design has a parameter no more, an
    /// expression drives it now, or its limits do not take the value.
    /// Returns the parameters whose values changed.
    pub fn use_simulation_values(
        &mut self,
        study: &str,
        from: KeptValues<'_>,
    ) -> Result<Vec<String>, ModelError> {
        let own = self.flow_study(study)?;
        let (source, parameters) = match from {
            KeptValues::Result(name) => {
                let kept = own
                    .kept_result(name)
                    .ok_or_else(|| invalid(format!("{study} has no kept result {name}")))?;
                (name.to_owned(), kept.result.parameters.clone())
            }
            KeptValues::Step(step) => {
                let range = self
                    .simulation_range(study)
                    .ok_or_else(|| invalid(format!("{study} has no solved range")))?;
                let row = step
                    .checked_sub(1)
                    .and_then(|i| range.rows.get(i))
                    .ok_or_else(|| {
                        invalid(format!("{study}'s range has no finished step {step}"))
                    })?;
                let snapshot = row.outcome.as_ref().map_err(|why| {
                    invalid(format!(
                        "step {step} of {study}'s range has no result: {why}"
                    ))
                })?;
                (format!("Step {step}"), snapshot.parameters.clone())
            }
        };
        if parameters.is_empty() {
            return Err(invalid(format!(
                "{source} was kept without parameters: there is no value to put back"
            )));
        }
        if let Some(gone) = parameters
            .iter()
            .find(|p| self.parameters().find(&p.name).is_none())
        {
            return Err(invalid(format!(
                "the values of {source} cannot be used: the design has no parameter {} any more",
                gone.name
            )));
        }
        let values: Vec<(String, f64)> =
            parameters.into_iter().map(|p| (p.name, p.value)).collect();
        self.put_parameter_values(format!("Use Values of {source}"), &values, true)
    }
}
