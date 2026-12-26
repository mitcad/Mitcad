// SPDX-License-Identifier: MIT
//! A designation applied to an airfoil as a preset (mitcad#6183): its
//! values set the profile's literal inputs and leave the formulas alone.
//!
//! An input is a *formula* when a parameter of its own does not hold it as
//! a plain number: an expression, a reference to a parameter of another
//! owner (a user parameter, another feature's dimension), or a parameter
//! that two inputs of the profile share. A formula that already gives the
//! preset's value stays without a word; one that gives another value is
//! kept and reported ([`KeptFormula`]), and the profile is then a custom
//! one until the user replaces the formula ([`Formulas::Replace`]) or
//! changes it.
//!
//! Another family has other inputs (mitcad#6187). The ones both have keep
//! their fields' names, and with them what they hold; a formula of an input
//! the new family does not have goes with the input and is reported
//! ([`DroppedFormula`]). [`change_family`] is the same without a
//! designation.

use std::collections::BTreeMap;

use super::definition::{AirfoilProfile, converted};
use super::family::AirfoilFamily;
use crate::expr::{Expr, Unit, with_decimal_points};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::values::ValueInput;
use mitcad_model_base::internal::values::split_named;
use mitcad_model_base::ratio::{is_ratio_slot, ratio_input};

/// What a preset does with the formulas in its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Formulas {
    /// They stay, and those that give another value are reported.
    #[default]
    Keep,
    /// The preset's numbers take their place.
    Replace,
}

/// A formula a preset left in place although it gives another value.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptFormula {
    /// The input's field: `thickness_ratio`.
    pub field: String,
    /// The formula as the input holds it.
    pub formula: String,
    /// What it gives now; None when it cannot be evaluated.
    pub value: Option<f64>,
    /// What the preset would have set.
    pub preset: f64,
}

/// A formula of an input the new profile's family does not have.
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedFormula {
    /// The input's field: `camber_ratio`.
    pub field: String,
    /// The formula as the input held it; of a parameter of the profile's
    /// own, which goes with the input, its expression.
    pub formula: String,
}

/// A preset applied: the inputs to submit (`AirfoilDef::resolve`, a
/// feature's edit), the formulas that keep the profile from being the
/// preset's, and the formulas there is no input for any more.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedPreset {
    pub profile: AirfoilProfile<ValueInput>,
    pub kept: Vec<KeptFormula>,
    pub dropped: Vec<DroppedFormula>,
}

/// Applies `preset` ([`AirfoilProfile::from_designation`]) to the profile
/// `current`: the inputs of a panel or a command as they are now, a stored
/// profile's from [`AirfoilProfile::inputs_of`], None for a new airfoil.
/// `owner` is the feature that owns the stored profile's parameters (None
/// before it exists).
///
/// Inputs are matched by their fields, so a preset of another family keeps
/// the formulas of the fields the two share and reports the others.
pub fn apply_preset(
    params: &Parameters,
    owner: Option<FeatureUid>,
    current: Option<&AirfoilProfile<ValueInput>>,
    preset: &AirfoilProfile<f64>,
    formulas: Formulas,
) -> AppliedPreset {
    let inputs = current.map(fields).unwrap_or_default();
    let mut kept = Vec::new();
    let mut set = |field: &str, value: f64| {
        let Some(input) = inputs.get(field) else {
            return ValueInput::Number(value);
        };
        match held(params, owner, field, input) {
            Held::Literal { name: None } if !shared(params, &inputs, input) => {
                ValueInput::Number(value)
            }
            Held::Literal { name: Some(name) } => {
                ValueInput::Name(format!("{name} = {}", number_text(value)))
            }
            _ if formulas == Formulas::Replace => ValueInput::Number(value),
            _ => {
                let now = evaluated(params, field, input);
                if now.is_none_or(|now| (now - value).abs() > 1e-12) {
                    kept.push(KeptFormula {
                        field: field.to_owned(),
                        formula: text_of(input),
                        value: now,
                        preset: value,
                    });
                }
                input.clone()
            }
        }
    };
    let profile = converted(preset.map_params("", &mut |field, value| Ok(set(field, *value))));
    let dropped = dropped(params, owner, &inputs, &profile);
    AppliedPreset {
        profile,
        kept,
        dropped,
    }
}

/// The profile `current` as one of another family, without a designation:
/// an input both have stays as it is, literal or formula, and the others
/// take the values of the family's first profile
/// ([`AirfoilFamily::start`]). So does a literal the new family cannot
/// have; a formula that gives such a value stays, and is refused by the
/// range with its reason. With [`Formulas::Replace`] a formula both have
/// becomes the number it gives now, treated as such a literal. The 6-series
/// and the 6A-series keep the family of their thickness, 64 as 64A, where
/// both have it.
///
/// `kept` is empty: nothing was to be set in place of a formula.
pub fn change_family(
    params: &Parameters,
    owner: Option<FeatureUid>,
    current: &AirfoilProfile<ValueInput>,
    family: AirfoilFamily,
    formulas: Formulas,
) -> AppliedPreset {
    let inputs = fields(current);
    let start = family.start().with_series_of(current);
    let fits = |field: &str, value: f64| {
        converted(start.map_params("", &mut |f, v| Ok(if f == field { value } else { *v })))
            .check()
            .is_ok()
    };
    let profile = converted(start.map_params("", &mut |field, first| {
        Ok(match inputs.get(field) {
            None => ValueInput::Number(*first),
            Some(input) => {
                let formula = is_formula(params, owner, &inputs, field, input);
                let now = evaluated(params, field, input);
                if formula && formulas == Formulas::Replace {
                    let number = now.filter(|value| fits(field, *value));
                    return Ok(ValueInput::Number(number.unwrap_or(*first)));
                }
                let stays = formula || now.is_none_or(|value| fits(field, value));
                match (stays, held(params, owner, field, input)) {
                    (true, _) => input.clone(),
                    (false, Held::Literal { name: Some(name) }) => {
                        ValueInput::Name(format!("{name} = {}", number_text(*first)))
                    }
                    (false, _) => ValueInput::Number(*first),
                }
            }
        })
    }));
    let dropped = dropped(params, owner, &inputs, &profile);
    AppliedPreset {
        profile,
        kept: Vec::new(),
        dropped,
    }
}

/// The formulas of `before` that `after`, a profile of another family or of
/// a file, has no input for. `owner` as [`apply_preset`] has it.
pub fn dropped_formulas(
    params: &Parameters,
    owner: Option<FeatureUid>,
    before: &AirfoilProfile<ValueInput>,
    after: &AirfoilProfile<ValueInput>,
) -> Vec<DroppedFormula> {
    dropped(params, owner, &fields(before), after)
}

/// The formulas of a profile, all of which an airfoil file's section has no
/// input for.
pub fn formulas_of(
    params: &Parameters,
    owner: Option<FeatureUid>,
    profile: &AirfoilProfile<ValueInput>,
) -> Vec<DroppedFormula> {
    without_place(params, owner, &fields(profile), &BTreeMap::new())
}

/// The inputs of a profile by their fields.
fn fields(profile: &AirfoilProfile<ValueInput>) -> BTreeMap<String, ValueInput> {
    let mut inputs = BTreeMap::new();
    converted(profile.map_params("", &mut |field, value| {
        inputs.insert(field.to_owned(), value.clone());
        Ok(())
    }));
    inputs
}

/// Whether two inputs of the profile are the parameter `input` names. Two
/// equal numbers (a camber and its place of 0 %) are no parameter.
fn shared(params: &Parameters, inputs: &BTreeMap<String, ValueInput>, input: &ValueInput) -> bool {
    let ValueInput::Name(name) = input else {
        return false;
    };
    let uses = |v: &ValueInput| matches!(v, ValueInput::Name(other) if other.trim() == name.trim());
    params.find(name.trim()).is_some() && inputs.values().filter(|v| uses(v)).count() > 1
}

/// Whether an input is a formula, as the module's description has it.
fn is_formula(
    params: &Parameters,
    owner: Option<FeatureUid>,
    inputs: &BTreeMap<String, ValueInput>,
    field: &str,
    input: &ValueInput,
) -> bool {
    match held(params, owner, field, input) {
        Held::Literal { name: Some(_) } => false,
        Held::Literal { name: None } => shared(params, inputs, input),
        Held::Formula => true,
    }
}

/// The formulas in `inputs` that `profile` has no input for.
fn dropped(
    params: &Parameters,
    owner: Option<FeatureUid>,
    inputs: &BTreeMap<String, ValueInput>,
    profile: &AirfoilProfile<ValueInput>,
) -> Vec<DroppedFormula> {
    without_place(params, owner, inputs, &fields(profile))
}

/// The formulas in `inputs` whose fields are not among those of `now`.
fn without_place(
    params: &Parameters,
    owner: Option<FeatureUid>,
    inputs: &BTreeMap<String, ValueInput>,
    now: &BTreeMap<String, ValueInput>,
) -> Vec<DroppedFormula> {
    inputs
        .iter()
        .filter(|(field, input)| {
            !now.contains_key(*field) && is_formula(params, owner, inputs, field, input)
        })
        .map(|(field, input)| {
            let text = text_of(input);
            let own = params
                .find(text.trim())
                .filter(|id| owner.is_some() && params.owner(*id) == owner)
                .and_then(|id| params.get(id));
            DroppedFormula {
                field: field.clone(),
                formula: own.map_or(text, |p| p.expression().to_owned()),
            }
        })
        .collect()
}

/// How an input holds its value.
enum Held {
    /// A plain number: as it is, in the owner's own parameter, or naming a
    /// new parameter (`Thick = 12 %`).
    Literal {
        name: Option<String>,
    },
    Formula,
}

fn held(params: &Parameters, owner: Option<FeatureUid>, field: &str, input: &ValueInput) -> Held {
    let text = match input {
        ValueInput::Number(_) => return Held::Literal { name: None },
        ValueInput::Name(text) => text.trim(),
    };
    // An empty field holds nothing to keep.
    if text.is_empty() {
        return Held::Literal { name: None };
    }
    let (name, value) = match split_named(text) {
        Some((name, value)) => (Some(name.to_owned()), value),
        None => (None, text),
    };
    if name.is_none()
        && let Some(id) = params.find(text)
    {
        let own = owner.is_some() && params.owner(id) == owner;
        let plain = params.get(id).is_some_and(|p| p.expr().is_plain_number());
        return if own && plain {
            Held::Literal { name: None }
        } else {
            Held::Formula
        };
    }
    if is_plain(field, value) {
        Held::Literal { name }
    } else {
        Held::Formula
    }
}

fn is_plain(field: &str, text: &str) -> bool {
    (is_ratio_slot(field) && matches!(ratio_input(text), Ok(Some(_))))
        || Expr::parse(&with_decimal_points(text)).is_ok_and(|e| e.is_plain_number())
}

/// What a unitless formula gives with the document's parameters; None for
/// one that does not evaluate.
fn evaluated(params: &Parameters, field: &str, input: &ValueInput) -> Option<f64> {
    let text = match input {
        ValueInput::Number(value) => return Some(*value),
        ValueInput::Name(text) => split_named(text).map_or(text.as_str(), |(_, rest)| rest),
    };
    if is_ratio_slot(field)
        && let Ok(Some(ValueInput::Number(value))) = ratio_input(text)
    {
        return Some(value);
    }
    params
        .table()
        .evaluate(&with_decimal_points(text), Unit::NONE)
        .ok()
        .map(|q| q.value)
}

fn text_of(input: &ValueInput) -> String {
    match input {
        ValueInput::Number(value) => number_text(*value),
        ValueInput::Name(text) => text.clone(),
    }
}

fn number_text(value: f64) -> String {
    crate::expr::value_to_expression(value, Unit::NONE)
}
