// SPDX-License-Identifier: MIT
//! The names a wing's definition gives its values (`Span = 800 mm`) and the
//! other values that use them (`Span / 4`), through an edit of the sections
//! (mitcad#7196, docs/wings.md "Names in an edit"): a use keeps its value,
//! and its link where the name is still there.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_model_base::internal::values::{split_named, value_uses_parameter};

use super::{Inputs, give_name};
use crate::expr::{
    Expr, format_number, format_number_exact, is_valid_name, replace_references,
    value_to_expression, with_decimal_points,
};
use crate::features::ValueInput;
use crate::features::wing::{WingDef, Wingtip};
use crate::parameters::{ParamId, Parameters};
use crate::ratio::is_ratio_slot;

/// What the wing of the timeline that a definition belongs to has of its
/// own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stored {
    /// The wing's own parameter of each slot that has one.
    pub slots: BTreeMap<String, ParamId>,
    /// Those of them that something besides the wing's own values uses.
    pub used_outside: BTreeSet<ParamId>,
}

/// A value whose parameter an edit changes; `was`: the formula, with that
/// name, of what it was.
#[derive(Debug)]
pub(super) struct Change {
    pub name: String,
    pub was: String,
}

/// A share as a factor in a formula.
pub(super) fn factor(share: f64) -> String {
    let short = format_number(share, 12);
    let near = |value: f64| (value - share).abs() <= 2e-12 * share.abs();
    if short.parse().is_ok_and(near) {
        short
    } else {
        format_number_exact(share)
    }
}

/// The values with their slots, in the order the model reads them.
fn values(def: &WingDef<ValueInput>) -> Vec<(String, ValueInput)> {
    let mut all = Vec::new();
    let _ = def.map_params(&mut |slot, input| {
        all.push((slot.to_owned(), input.clone()));
        Ok::<(), String>(())
    });
    all
}

/// Puts the values back, as [`values`] gave them.
fn put(def: &mut WingDef<ValueInput>, all: Vec<(String, ValueInput)>) -> Result<(), String> {
    let mut all = all.into_iter();
    let mut changed = def.map_params(&mut |_, input| {
        Ok::<_, String>(all.next().map_or_else(|| input.clone(), |(_, value)| value))
    })?;
    // A flat end that is written out stays so.
    if matches!(def.wingtip.as_deref(), Some(Wingtip::Flat)) {
        changed.wingtip.clone_from(&def.wingtip);
    }
    *def = changed;
    Ok(())
}

/// The name a value gives its parameter, and the rest of it.
fn parts(input: &ValueInput) -> Option<(Option<&str>, &str)> {
    let ValueInput::Name(text) = input else {
        return None;
    };
    Some(match split_named(text) {
        Some((name, value)) => (Some(name), value),
        None => (None, text.trim()),
    })
}

fn named(name: Option<&str>, value: &str) -> ValueInput {
    ValueInput::Name(match name {
        Some(name) => format!("{name} = {value}"),
        None => value.to_owned(),
    })
}

fn uses(text: &str, name: &str) -> bool {
    Expr::parse(&with_decimal_points(text)).is_ok_and(|e| e.references().contains(&name))
}

/// `text` with `value` where it uses `name`.
fn replaced(text: &str, name: &str, value: &str) -> String {
    let points = with_decimal_points(text);
    match Expr::parse(&points) {
        Ok(_) if points.trim() == name => value.to_owned(),
        Ok(expr) => {
            let alone = is_valid_name(value) || value.parse::<f64>().is_ok();
            let value = if alone {
                value.to_owned()
            } else {
                format!("({value})")
            };
            replace_references(&points, &expr, name, &value)
        }
        Err(_) => text.to_owned(),
    }
}

impl Inputs<'_> {
    /// The wing's own parameter of this name.
    pub(super) fn own(&self, name: &str) -> Option<ParamId> {
        self.parameters
            .find(name)
            .filter(|id| self.owner.is_some() && self.parameters.owner(*id) == self.owner)
    }

    /// The wing's own parameter in the slot.
    pub(super) fn own_in(&self, slot: &str) -> Option<ParamId> {
        self.stored
            .and_then(|stored| stored.slots.get(slot))
            .copied()
    }

    /// The names by which other values know the one in this slot, when an
    /// edit sets it: the one it gives, and its parameter's own.
    pub(super) fn names_in(&self, slot: &str, input: &ValueInput) -> Vec<String> {
        let given = parts(input).and_then(|(name, _)| name).map(str::to_owned);
        let own = self
            .own_in(slot)
            .filter(|id| !self.keeps_own(input, *id))
            .map(|id| self.parameters.name(id));
        let mut names: Vec<String> = given.into_iter().chain(own).collect();
        names.dedup();
        names
    }

    /// The name of the slot's own parameter that setting the value changes
    /// for something outside the wing.
    pub(super) fn used_outside(&self, slot: &str, input: &ValueInput) -> Option<String> {
        let stored = self.stored?;
        self.own_in(slot)
            .filter(|id| stored.used_outside.contains(id) && !self.keeps_own(input, *id))
            .map(|id| self.parameters.name(id))
    }

    /// Whether a value that uses its slot's own parameter `id` leaves that
    /// one as it is: a formula with it does, its name alone is the slot
    /// itself.
    fn keeps_own(&self, input: &ValueInput, id: ParamId) -> bool {
        let itself = parts(input).is_some_and(|(_, text)| text == self.parameters.name(id));
        !itself && value_uses_parameter(self.parameters, input, id)
    }

    /// The design's parameters with the values of `def`, as the command that
    /// stores it would leave them. A value that cannot be set is left out:
    /// what uses it then says so.
    pub(super) fn with_values_of(&self, def: &WingDef<ValueInput>) -> Parameters {
        let mut parameters = self.parameters.clone();
        for (slot, input) in values(def) {
            let own = self.own_in(&slot);
            if let Some((Some(name), _)) = parts(&input) {
                if let Some(id) = own.filter(|_| parameters.find(name).is_none()) {
                    let _ = parameters.rename(id, name);
                }
                let _ = give_name(&mut parameters, &slot, &input);
                continue;
            }
            let Some(id) = own else { continue };
            let known = parts(&input).is_some_and(|(_, text)| parameters.find(text).is_some());
            if known || value_uses_parameter(&parameters, &input, id) {
                continue;
            }
            let unit = self.unit(&slot);
            let expression = match Self::plain(&slot, &input) {
                Ok(ValueInput::Number(number)) => value_to_expression(number, unit),
                Ok(ValueInput::Name(text)) => text,
                Err(_) => continue,
            };
            let _ = parameters.update(id, &expression, unit);
        }
        parameters
    }

    /// A slot's value so that it means the same in another value's formula.
    fn written(&self, slot: &str, value: &str) -> Result<String, String> {
        let input = Self::plain(slot, &ValueInput::Name(value.to_owned()))?;
        Ok(match input {
            ValueInput::Number(number) => value_to_expression(number, self.unit(slot)),
            // A bare number has the unit of its own slot.
            ValueInput::Name(text) if text.parse::<f64>().is_ok() => {
                value_to_expression(self.evaluated(slot, &text)?, self.unit(slot))
            }
            ValueInput::Name(text) => text,
        })
    }

    /// The input of a section that goes, for the one that takes it over: a
    /// name that a parameter of the wing already has stays with that one.
    pub(super) fn taken_over(&self, input: &ValueInput) -> ValueInput {
        match parts(input) {
            Some((Some(name), value)) if self.own(name).is_some() => named(None, value),
            _ => input.clone(),
        }
    }
}

/// Rewrites every use of the changed values to what they were: `Span / 4`
/// becomes `(Span / 0.75) / 4`. A value that is only the name of its own
/// parameter is rewritten in that parameter's formula.
pub(super) fn keep_uses(
    def: &mut WingDef<ValueInput>,
    changes: &[Change],
    inputs: &Inputs<'_>,
) -> Result<(), String> {
    let mut all = values(def);
    let mut any = false;
    for (slot, input) in &mut all {
        let Some((name, text)) = parts(input) else {
            continue;
        };
        let own = inputs
            .own_in(slot)
            .and_then(|id| inputs.parameters.get(id))
            .filter(|own| own.name() == text && changes.iter().all(|c| c.name != text));
        let before = own.map_or(text, |own| own.expression());
        let mut after = before.to_owned();
        for Change { name, was } in changes {
            if uses(&after, name) {
                after = replaced(&after, name, was);
            }
        }
        if after != before {
            *input = named(name, &after);
            any = true;
        }
    }
    if any { put(def, all) } else { Ok(()) }
}

/// Puts the names in order after an edit: the model reads the values from
/// the root outwards, and a name has to be given before it is used. Where
/// the value that gave one is gone or comes later now, the first value that
/// is only that name gives it, and a formula before that one, or every
/// one when there is none, gets the named value written into it.
pub(super) fn settle(
    before: &WingDef<ValueInput>,
    def: &mut WingDef<ValueInput>,
    inputs: &Inputs<'_>,
) -> Result<(), String> {
    let given: Vec<(String, String, String)> = values(before)
        .iter()
        .filter_map(|(slot, input)| match parts(input) {
            Some((Some(name), value)) => Some((slot.clone(), name.to_owned(), value.to_owned())),
            _ => None,
        })
        .collect();
    if given.is_empty() {
        return Ok(());
    }
    let mut all = values(def);
    let mut any = false;
    // A later one may use an earlier one: the last first.
    for (slot, name, value) in given.into_iter().rev() {
        let place = all
            .iter()
            .position(|(_, input)| matches!(parts(input), Some((Some(n), _)) if n == name));
        // A parameter that the wing already has is known everywhere.
        let known = inputs.own(&name).is_some();
        if known && place.is_some() {
            continue;
        }
        let early: Vec<usize> = (0..place.unwrap_or(all.len()))
            .filter(|i| parts(&all[*i].1).is_some_and(|(_, text)| uses(text, &name)))
            .collect();
        if early.is_empty() {
            continue;
        }
        any = true;
        let (slot, value) = match place {
            Some(at) => {
                let now = parts(&all[at].1).map_or("", |(_, value)| value);
                (all[at].0.clone(), now.to_owned())
            }
            None => (slot, value),
        };
        let written = inputs.written(&slot, &value)?;
        for i in early {
            let (to, input) = &all[i];
            let Some((own_name, text)) = parts(input) else {
                continue;
            };
            if text == name && own_name.is_none() && !known {
                // A percentage is one in a ratio only.
                let same = is_ratio_slot(&slot) == is_ratio_slot(to);
                all[i].1 = named(Some(&name), if same { &value } else { &written });
                if let Some(at) = place {
                    all[at].1 = named(None, &name);
                }
                break;
            }
            let now = named(own_name, &replaced(text, &name, &written));
            all[i].1 = now;
        }
    }
    if any { put(def, all) } else { Ok(()) }
}
