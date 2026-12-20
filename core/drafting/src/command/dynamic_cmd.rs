// SPDX-License-Identifier: MIT
//! Dynamic Value on the command line (mitcad#5191): a dynamic block's
//! reference picked as Visibility State picks one, then one of its
//! parameters MitCad sets (by its label), then its value: one of a
//! distance's listed values, or a distance typed or measured; a flip's,
//! a visibility parameter's or a lookup table's states and rows as
//! options; an XY parameter's horizontal, then its vertical distance.
//! The value each step offers as the default is the one the reference
//! holds. The work is `crate::dynamic`'s, so that the command line and the
//! JSON command `drafting_set_dynamic_value` do the same.

use super::input::show_number;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::blocks::reference_at;
use crate::dynamic::layout::{Parameter, ParameterKind, ValueSet};
use crate::dynamic::{
    DynamicBlock, DynamicValue, ReferenceValue, dynamic_block, flip_states, label_of, lookup_rows,
    parameter_named, reference, set_dynamic_value,
};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// Dynamic Value: a value of a dynamic block's reference.
#[derive(Default)]
pub struct DynamicValueCommand {
    reference: Option<Handle>,
    /// The parameter, by its name.
    parameter: Option<String>,
    /// An XY parameter's horizontal distance, taken before its vertical.
    x: Option<f64>,
}

pub fn make_dynamic_value() -> Box<dyn Command> {
    Box::<DynamicValueCommand>::default()
}

/// A reference's dynamic block and its values that can be set.
fn settable(
    d: &Drafting,
    space: &SpaceId,
    h: Handle,
) -> Option<(DynamicBlock, Vec<ReferenceValue>)> {
    let e = d.space(space)?.get(h)?;
    let r = reference(d, e)?;
    let def = dynamic_block(d, r.block)?;
    let values = r.values.into_iter().filter(|v| v.settable).collect();
    Some((def, values))
}

/// A distance's step: one of its listed values, the current one the
/// default when listed; else a distance, the current one the default.
fn distance_step(prompt: &str, set: Option<&ValueSet>, current: f64) -> Request {
    let Some(list) = set.and_then(|s| s.allowed()) else {
        return Request::new(Ask::Distance, prompt).default(Value::Distance(current));
    };
    // Each value by its stored digits, shown as the command line shows a
    // number.
    let mut request = Request::new(Ask::Choice, prompt);
    for v in list {
        request = request.option(&v.to_string(), &show_number(*v));
    }
    let close = |v: &&f64| (*v - current).abs() <= 1e-6 * v.abs().max(current.abs()).max(1.0);
    if let Some(v) = list.iter().find(close) {
        request = request.default(Value::Option(v.to_string()));
    }
    request
}

/// A choice of texts, the current one the default (Grip Edit's lookup and
/// visibility grips too, mitcad#5230).
pub(super) fn text_step(prompt: &str, options: &[String], current: Option<&str>) -> Request {
    let mut request = Request::new(Ask::Choice, prompt);
    for o in options {
        request = request.option(o, o);
    }
    match current {
        Some(c) if options.iter().any(|o| o == c) => request.default(Value::Option(c.to_string())),
        _ => request,
    }
}

/// The step of a parameter's value.
fn value_step(
    def: &DynamicBlock,
    p: &Parameter,
    current: &DynamicValue,
    x: Option<f64>,
) -> Request {
    let text = match current {
        DynamicValue::Text(t) => Some(t.as_str()),
        _ => None,
    };
    match (p.kind, current) {
        (
            ParameterKind::Linear
            | ParameterKind::HorizontalConstraint
            | ParameterKind::VerticalConstraint,
            DynamicValue::Number(v),
        ) => distance_step(label_of(p), p.values.as_ref(), *v),
        (ParameterKind::Xy, DynamicValue::Pair([cx, cy])) => match x {
            None => distance_step(label_of(p), p.values.as_ref(), *cx),
            Some(_) => {
                let prompt = p
                    .y_label
                    .as_deref()
                    .filter(|l| !l.trim().is_empty())
                    .unwrap_or("Vertical distance");
                distance_step(prompt, p.y_values.as_ref(), *cy)
            }
        },
        (ParameterKind::Flip, _) => text_step(label_of(p), &flip_states(p), text),
        (ParameterKind::Visibility, _) => text_step("Visibility state", &p.states, text),
        (ParameterKind::Lookup, _) => text_step(label_of(p), &lookup_rows(def, p), text),
        _ => Request::new(Ask::Choice, label_of(p)),
    }
}

/// A distance a step gave: a listed value's option, a typed or measured
/// distance.
fn distance_of(value: &Value) -> Result<f64, String> {
    match value {
        Value::Distance(v) | Value::Number(v) => Ok(*v),
        Value::Option(text) => text
            .trim()
            .parse::<f64>()
            .map_err(|_| "Type a distance.".to_string()),
        _ => Err("Type a distance.".to_string()),
    }
}

impl Command for DynamicValueCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let Some(h) = self.reference else {
            return Request::new(Ask::Point, "Select a dynamic block reference");
        };
        let Some((def, values)) = settable(drafting, space, h) else {
            return Request::new(Ask::Choice, "Parameter");
        };
        let Some(name) = &self.parameter else {
            let mut request = Request::new(Ask::Choice, "Parameter");
            for v in &values {
                request = request.option(&v.parameter, &v.label);
            }
            return match values.first() {
                Some(v) => request.default(Value::Option(v.parameter.clone())),
                None => request,
            };
        };
        let found = parameter_named(&def, name).zip(
            values
                .iter()
                .find(|v| v.parameter.eq_ignore_ascii_case(name)),
        );
        match found {
            Some((p, v)) => value_step(&def, p, &v.value, self.x),
            None => Request::new(Ask::Choice, "Parameter"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(h) = self.reference else {
            let Value::Point(p) = value else {
                return Err("Click a dynamic block's reference.".to_string());
            };
            let store = cx
                .drafting
                .space(cx.space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            let h =
                reference_at(store, p).ok_or_else(|| "No block reference is there.".to_string())?;
            let any = settable(cx.drafting, cx.space, h).is_some_and(|(_, v)| !v.is_empty());
            if !any {
                return Err("The block reference has no values MitCad can set.".to_string());
            }
            self.reference = Some(h);
            return Ok(Step::Next);
        };
        let Some(name) = self.parameter.clone() else {
            let Value::Option(name) = value else {
                return Err("Choose one of the block's parameters.".to_string());
            };
            self.parameter = Some(name);
            return Ok(Step::Next);
        };
        let (def, _) = settable(cx.drafting, cx.space, h)
            .ok_or_else(|| "The entity is no dynamic block's reference.".to_string())?;
        let p = parameter_named(&def, &name)
            .ok_or_else(|| format!("The block has no parameter “{name}”."))?;
        let chosen = match p.kind {
            ParameterKind::Linear
            | ParameterKind::HorizontalConstraint
            | ParameterKind::VerticalConstraint => DynamicValue::Number(distance_of(&value)?),
            ParameterKind::Xy => match self.x {
                None => {
                    self.x = Some(distance_of(&value)?);
                    return Ok(Step::Next);
                }
                Some(x) => DynamicValue::Pair([x, distance_of(&value)?]),
            },
            _ => match value {
                Value::Option(text) | Value::Text(text) => DynamicValue::Text(text),
                _ => return Err(format!("Choose one of the values of “{}”.", label_of(p))),
            },
        };
        set_dynamic_value(cx.drafting, cx.space, h, &name, &chosen)?;
        Ok(Step::Done)
    }
}
