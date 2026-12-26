// SPDX-License-Identifier: MIT
//! Values in commands and the model's command error (moved down from the
//! model's `features` and `document`, mitcad#780, so that the sketch below
//! the model's core resolves its dimension values as the document does):
//! [`ValueInput`], a parameter name, an expression or a number;
//! [`resolve_value`], which turns one into a parameter; [`ModelError`], a
//! rejected command. The model re-exports them at their old paths
//! (`mitcad_model::features::ValueInput`, `mitcad_model::ModelError`).

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::expr::{
    Expr, ParamSpec, ParseErrorKind, Unit, is_valid_name, value_to_expression, with_decimal_points,
};
use crate::ids::FeatureUid;
use crate::monitor::Cancelled;
use crate::parameters::{ParamId, ParameterError, Parameters, describe, fits_slot, slot_unit};
use crate::ratio::{is_ratio_slot, ratio_input};

/// A value in a command: a parameter by name, or a number that becomes a
/// new dimension parameter of the feature (`d4`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ValueInput {
    Number(f64),
    Name(String),
}

/// Rejected command; the document is left unchanged.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelError {
    NoSuchFeature(FeatureUid),
    /// A reference or a value the command cannot accept.
    Invalid(String),
    /// Deleting the feature would break the features that use it.
    Dependents {
        feature: String,
        dependents: Vec<String>,
    },
    Parameter(ParameterError),
    /// The computation was cancelled through the monitor (P7).
    Cancelled,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchFeature(uid) => write!(f, "feature {uid} does not exist"),
            Self::Invalid(message) => f.write_str(message),
            Self::Dependents {
                feature,
                dependents,
            } => write!(
                f,
                "{feature} is used by {}; delete them too, or change them first",
                dependents.join(", ")
            ),
            Self::Parameter(error) => error.fmt(f),
            Self::Cancelled => Cancelled.fmt(f),
        }
    }
}

impl std::error::Error for ModelError {}

impl From<ParameterError> for ModelError {
    fn from(error: ParameterError) -> Self {
        Self::Parameter(error)
    }
}

impl From<Cancelled> for ModelError {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

fn invalid(message: impl Into<String>) -> ModelError {
    ModelError::Invalid(message.into())
}

/// Resolves one command value (see the model's `DocState::resolve`): an existing
/// parameter by name, or a number or an expression for the slot's own
/// parameter (`old`, when the feature owns it) or a new dimension
/// parameter. Numbers are millimetres or radians; new parameters show
/// lengths in millimetres and angles in degrees (see [`slot_unit`]).
#[doc(hidden)]
pub fn resolve_value(
    params: &mut Parameters,
    slot: &str,
    value: &ValueInput,
    owner: FeatureUid,
    comment: &str,
    old: Option<&ParamId>,
) -> Result<(ParamId, Option<String>), ModelError> {
    resolve_value_as(params, slot, None, value, owner, comment, old)
}

/// [`resolve_value`] with the slot's unit given (`unit`) instead of read
/// from its name: a derived part's `parameters.<name>` slot takes the
/// unit of its source's parameter (mitcad#801), a text, an angle or a
/// count. None: the slot's own unit ([`slot_unit`]).
#[doc(hidden)]
pub fn resolve_value_as(
    params: &mut Parameters,
    slot: &str,
    unit: Option<Unit>,
    value: &ValueInput,
    owner: FeatureUid,
    comment: &str,
    old: Option<&ParamId>,
) -> Result<(ParamId, Option<String>), ModelError> {
    let unit = match unit.unwrap_or_else(|| slot_unit(slot)) {
        Unit::MM => Unit::of_length(params.context().default_length_unit),
        unit => unit,
    };
    // `12 %` in a slot that holds a ratio is the fraction 0.12 (mitcad#6183).
    let percent = match value {
        ValueInput::Name(text) if is_ratio_slot(slot) => {
            ratio_input(text).map_err(|e| invalid(format!("{slot}: {e}")))?
        }
        _ => None,
    };
    let value = percent.as_ref().unwrap_or(value);
    if unit.is_text()
        && let ValueInput::Number(number) = value
    {
        return Err(invalid(format!(
            "{slot}: the value is a text, not the number {number}"
        )));
    }
    let own = old.copied().filter(|id| params.owner(*id) == Some(owner));
    let in_slot = |e: ParameterError| invalid(format!("{slot}: {e}"));
    let expression = match value {
        ValueInput::Number(number) => {
            if !number.is_finite() {
                return Err(invalid(format!(
                    "{slot}: the value must be a finite number, got {number}"
                )));
            }
            if let Some(id) = own {
                params.set_value(id, *number).map_err(in_slot)?;
                return Ok((id, None));
            }
            value_to_expression(*number, unit)
        }
        ValueInput::Name(text) => {
            if let Some((name, rest)) = split_named(text) {
                return resolve_named(params, slot, unit, (name, rest), owner, comment, old);
            }
            if let Some(id) = params.find(text.trim()) {
                let param = params.get(id).expect("found");
                // A design from before mitcad#662 may use a length parameter
                // in a count slot (its load warning says so); the slot keeps
                // it until it is changed.
                if !fits_slot(param.unit(), unit) && old != Some(&id) {
                    return Err(invalid(format!(
                        "{slot}: parameter {} is {}, not {}",
                        param.name(),
                        describe(param.unit()),
                        describe(unit)
                    )));
                }
                return Ok((id, None));
            }
            if is_valid_name(text.trim()) {
                return Err(invalid(format!(
                    "{slot}: parameter {} does not exist",
                    text.trim()
                )));
            }
            // `Pattern Extent = 5 mm`: no parameter name, said as that and
            // not as an expression's fault (mitcad#6560).
            if let Err(error) = Expr::parse(text)
                && matches!(error.kind, ParseErrorKind::BadName { .. })
            {
                return Err(invalid(format!("{slot}: {}", error.message())));
            }
            if let Some(id) = own {
                set_own_expression(params, id, text, unit).map_err(in_slot)?;
                return Ok((id, None));
            }
            text.clone()
        }
    };
    let id = params
        .add_dimension(&expression, unit, comment, Some(owner))
        .map_err(in_slot)?;
    Ok((id, Some(params.name(id))))
}

/// Sets the expression of a slot's own parameter `id`. Its bare numbers
/// are read in the slot's unit `unit` (the document's length unit for a
/// length), as the `evaluate` query and a new parameter of the slot read
/// them (mitcad#1452): an own length parameter made in another length unit,
/// before `set_units` changed the document's, takes the slot's unit with
/// the expression, so that `0.25 * 2` typed in an inch design is 12.7 mm,
/// not 0.5 mm. Any other parameter keeps its unit.
fn set_own_expression(
    params: &mut Parameters,
    id: ParamId,
    expression: &str,
    unit: Unit,
) -> Result<(), ParameterError> {
    let current = params.get(id).map(|p| p.unit());
    match current {
        Some(current) if other_length_unit(current, unit) => {
            params.update(id, expression, unit)?;
        }
        _ => {
            params.set_expression(id, expression)?;
        }
    }
    Ok(())
}

/// Whether `unit` and `slot` are both plain lengths (`mm`, `in`; not an
/// area, an angle, a count or a text) in two different length units.
fn other_length_unit(unit: Unit, slot: Unit) -> bool {
    let plain = |u: Unit| match u.length() {
        Some((length, 1)) if u == Unit::of_length(length) => Some(length),
        _ => None,
    };
    matches!((plain(unit), plain(slot)), (Some(a), Some(b)) if a != b)
}

/// Whether a command value uses the parameter `id`, by its name or through
/// other parameters (mitcad#1535): the expression of `value`, or of
/// `name = expression` when `name` is another name than the parameter's.
/// `id` itself renamed (`BuckleDiameter = …`) is no use: that form names
/// and sets the slot's own parameter as before. False for a number, and
/// for text that does not parse (the command then says why).
#[doc(hidden)]
pub fn value_uses_parameter(params: &Parameters, value: &ValueInput, id: ParamId) -> bool {
    let ValueInput::Name(text) = value else {
        return false;
    };
    let Some(own) = params.get(id) else {
        return false;
    };
    let expression = match split_named(text) {
        Some((name, _)) if name == own.name() => return false,
        Some((_, rest)) => rest,
        None => text.as_str(),
    };
    let Ok(parsed) = Expr::parse(&with_decimal_points(expression)) else {
        return false;
    };
    let mut seen: BTreeSet<ParamId> = BTreeSet::new();
    let mut next: Vec<ParamId> = parsed
        .references()
        .into_iter()
        .filter_map(|name| params.find(name))
        .collect();
    while let Some(p) = next.pop() {
        if p == id {
            return true;
        }
        if seen.insert(p)
            && let Some(param) = params.get(p)
        {
            next.extend(param.dependencies().iter().copied());
        }
    }
    false
}

/// Splits `name = expression` (mitcad#231): a single `=` after a word.
/// Expressions compare with `==`, so a single `=` is never one of theirs.
#[doc(hidden)]
pub fn split_named(text: &str) -> Option<(&str, &str)> {
    let at = text.find('=')?;
    if text[at + 1..].starts_with('=') {
        return None;
    }
    let name = text[..at].trim();
    let word = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    word.then_some((name, text[at + 1..].trim()))
}

/// `name = expression` in a slot: the slot's own parameter (or the one it
/// uses, when that has the name) is renamed and takes the expression, or a
/// new dimension parameter of that name is made. A name another parameter
/// has, or an invalid one, is refused.
fn resolve_named(
    params: &mut Parameters,
    slot: &str,
    unit: Unit,
    (name, expression): (&str, &str),
    owner: FeatureUid,
    comment: &str,
    old: Option<&ParamId>,
) -> Result<(ParamId, Option<String>), ModelError> {
    let in_slot = |e: ParameterError| invalid(format!("{slot}: {e}"));
    if expression.is_empty() {
        return Err(invalid(format!("{slot}: “{name} =” needs a value")));
    }
    let target = old
        .copied()
        .filter(|id| params.owner(*id) == Some(owner) || params.name(*id) == name);
    if let Some(id) = target {
        params.rename(id, name).map_err(in_slot)?;
        if params.owner(id) == Some(owner) {
            set_own_expression(params, id, expression, unit).map_err(in_slot)?;
        } else {
            params.set_expression(id, expression).map_err(in_slot)?;
        }
        return Ok((id, None));
    }
    let spec = ParamSpec::model(name, expression, unit).with_comment(comment);
    let id = params.add(spec, Some(owner)).map_err(in_slot)?;
    Ok((id, Some(params.name(id))))
}
