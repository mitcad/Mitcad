// SPDX-License-Identifier: MIT
//! Several parameters set to plain values with one rebuild (mitcad#7909):
//! an agent's array of `set_parameter` commands for a box's length, width
//! and height rebuilt the design once for each, 34 s apiece where a later
//! fillet fails slowly.
//!
//! The values are set in their order on one copy of the state, so that each
//! is checked, limited and reported as if it were set alone, and the
//! features are evaluated once, after the last. That is the same design as
//! setting them one after the other, since a feature is evaluated from the
//! state alone. Where the states in between can count, nothing is done and
//! the caller sets them one by one.

use super::{Document, ModelError, invalid};
use crate::configurations::Configurations;
use crate::expr::with_decimal_points;
use crate::features::ValueInput;
use crate::kernel::Kernel;
use crate::parameters::ParamId;

impl<K: Kernel> Document<K> {
    /// Sets each parameter of `values` to its number (millimetres or
    /// radians) or to its text without references (`60 mm`), as one undo
    /// step with one evaluation. For each, the parameters whose values
    /// changed, as [`Document::set_parameter_value`] and
    /// [`Document::set_parameter_expression`] give them.
    ///
    /// None, and the document as it was, where they have to be set one by
    /// one: a parameter is named twice, unknown, a text, or changed by
    /// another of them; a text refers to a parameter or a table; the design
    /// has configurations, features suppressed by a condition, or joints and
    /// assembly constraints, which go on from where the last evaluation left
    /// them; or a value is refused, so that the refusal is the one its own
    /// command gives. An error only where the evaluation was cancelled.
    pub fn set_parameters_together(
        &mut self,
        values: &[(String, ValueInput)],
    ) -> Result<Option<Vec<Vec<String>>>, ModelError> {
        if self.state.configurations != Configurations::default()
            || !self.state.bindings.suppressed_when.is_empty()
            || !self.result.joints.joints.is_empty()
            || !self.result.joints.constraints.is_empty()
        {
            return Ok(None);
        }
        let mut ids: Vec<ParamId> = Vec::with_capacity(values.len());
        for (name, _) in values {
            let parameters = &self.state.parameters;
            let Some(id) = parameters.find(name) else {
                return Ok(None);
            };
            if ids.contains(&id) || parameters.get(id).is_none_or(|p| p.is_text()) {
                return Ok(None);
            }
            ids.push(id);
        }
        // As the commands themselves: a value a parameter has already is no
        // change, and only changes make an undo step.
        let given: Vec<(ParamId, &str, &ValueInput)> = ids
            .iter()
            .zip(values)
            .map(|(id, (name, value))| (*id, name.as_str(), value))
            .collect();
        let has_already = |id: ParamId, value: &ValueInput| {
            self.state.parameters.get(id).is_some_and(|p| match value {
                ValueInput::Number(value) => p.value() == *value && p.unclamped() == *value,
                ValueInput::Name(text) => p.expression() == with_decimal_points(text),
            })
        };
        let kept: Vec<bool> = given
            .iter()
            .copied()
            .map(|(id, _, value)| has_already(id, value))
            .collect();
        let Some(last) = kept.iter().rposition(|kept| !kept) else {
            return Ok(Some(vec![Vec::new(); values.len()]));
        };
        let label = format!("Change {}", given[last].1);
        let set = self.apply_with(|state| {
            // (Read by nobody: every refusal here is None below.)
            let one_by_one = || invalid(String::new());
            let mut changes = Vec::with_capacity(given.len());
            let mut recompute = false;
            for ((id, _, value), kept) in given.iter().copied().zip(kept) {
                if kept {
                    changes.push(Vec::new());
                    continue;
                }
                let changed = match value {
                    ValueInput::Number(value) => {
                        recompute = true;
                        state.parameters.set_value(id, *value)?
                    }
                    ValueInput::Name(text) => {
                        let unit = state.parameters.get(id).ok_or_else(one_by_one)?.unit();
                        let changed = state.parameters.update(id, text, unit)?;
                        let refers = state.parameters.get(id).is_none_or(|p| {
                            !p.dependencies().is_empty() || !p.table_references().is_empty()
                        });
                        if refers {
                            return Err(one_by_one());
                        }
                        recompute |= !changed.is_empty();
                        changed
                    }
                };
                if changed
                    .iter()
                    .any(|other| *other != id && ids.contains(other))
                {
                    return Err(one_by_one());
                }
                changes.push(
                    changed
                        .iter()
                        .map(|id| state.parameters.name(*id))
                        .collect::<Vec<_>>(),
                );
            }
            Ok((label, changes, recompute))
        });
        match set {
            Ok(changes) => Ok(Some(changes)),
            Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
            Err(_) => Ok(None),
        }
    }
}
