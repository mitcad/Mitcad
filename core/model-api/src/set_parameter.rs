// SPDX-License-Identifier: MIT
//! The `set_parameter` command's work (reference/parameters.md): a
//! parameter's expression, limits, group and form properties set in one
//! undo step, and one value set on a copy of the design for the
//! `parameter_range` query (mitcad#6633: a query runs no command, or
//! compiling the queries for a kernel compiles every command with them;
//! `tools/light-checks/query-commands.py`).

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use super::comments::CommentsOps;
use super::{
    ApiError, Expression, configurations, expression_of, kept_number_moves, limits,
    parameter_forms, parameter_refusal, parse_unit,
};
use mitcad_model::Document;
use mitcad_model::expr::value_to_expression;
use mitcad_model::features::ValueInput;
use mitcad_model::kernel::Kernel;

/// The fields of `set_parameter` as given: a field left out is None, one
/// given as `null` is `Some(Null)` where the command tells the two apart.
#[derive(Default)]
pub(crate) struct ParameterChange {
    pub name: String,
    pub value: Option<ValueInput>,
    pub expression: Option<String>,
    pub unit: Option<String>,
    pub comment: Option<String>,
    pub favorite: Option<bool>,
    pub min: Option<Value>,
    pub max: Option<Value>,
    pub step: Option<Value>,
    pub strict: Option<bool>,
    pub values: Option<Value>,
    pub group: Option<String>,
    pub value_type: Option<Value>,
    pub published: Option<Value>,
    pub label: Option<Value>,
    pub help: Option<Value>,
    pub widget: Option<Value>,
    pub value_labels: Option<Value>,
    pub value_pictures: Option<Value>,
    pub visible_when: Option<Value>,
    pub formula: Option<Value>,
    pub reset: bool,
    pub per_occurrence: Option<bool>,
}

/// `set_parameter` on a document, as an extension trait (mitcad#777).
pub(crate) trait SetParameterOps {
    /// Runs the command's change; the caller has the design policy's
    /// checks on ([`Document::with_policy_checks`]).
    fn set_parameter_command(&mut self, change: ParameterChange) -> Result<Value, ApiError>;

    /// The parameter set to `value` on a copy of the design that is thrown
    /// away after it was read: `set_parameter`'s change with what the
    /// command has around it that a reader of the copy can see (the design
    /// policy's checks, the comments' places). The command's answer, the
    /// drawings' offsets and the picks of a design edited in place are not
    /// worked out: a value adds no pick, and nobody reads the copy's.
    fn try_parameter_value(&mut self, name: &str, value: f64) -> Result<(), ApiError>;
}

impl<K: Kernel> SetParameterOps for Document<K> {
    fn set_parameter_command(&mut self, change: ParameterChange) -> Result<Value, ApiError> {
        let ParameterChange {
            name,
            value,
            expression,
            unit,
            comment,
            favorite,
            min,
            max,
            step,
            strict,
            values,
            group,
            value_type,
            published,
            label,
            help,
            widget,
            value_labels,
            value_pictures,
            visible_when,
            formula,
            reset,
            per_occurrence,
        } = change;
        let unit = unit.as_deref().map(parse_unit).transpose()?;
        let mut changed = Vec::new();
        // Its form properties (mitcad#2691): a formula set without
        // an expression becomes the expression.
        let form = parameter_forms::FormInput {
            published,
            favorite,
            label,
            help,
            widget,
            value_labels,
            value_pictures,
            visible_when,
            formula,
            reset,
            per_occurrence,
        }
        .edit(value.is_some() || expression.is_some())?;
        // Every part of the command is one undo step, named as its
        // first part.
        let depth = self.undo_depth();
        let limits = limits::LimitInput {
            min,
            max,
            step,
            strict,
            values,
            value_type,
        };
        // The cascade of configuration rules runs on a value change
        // (mitcad#799); a comment or a favourite moves nothing.
        let edits_value =
            limits.is_given() || value.is_some() || expression.is_some() || unit.is_some();
        if limits.is_given() {
            // With the expression and unit in one step (mitcad#665).
            let current = self
                .parameters()
                .find(&name)
                .and_then(|id| self.parameters().get(id))
                .map(|p| p.limits().clone())
                .ok_or_else(|| ApiError(format!("unknown parameter {name}")))?;
            let limits = limits.apply_to(current)?;
            let expression = match (value, expression) {
                (None, None) => None,
                (value, expression) => Some(match expression_of(value, expression)? {
                    Expression::Number(value) => {
                        let id = self.parameters().find(&name).expect("found above");
                        let unit = unit
                            .unwrap_or_else(|| self.parameters().get(id).expect("found").unit());
                        value_to_expression(value, unit)
                    }
                    Expression::Text(text) => text,
                }),
            };
            changed = self
                .set_parameter_limits(&name, limits, expression.as_deref(), unit)
                .map_err(|e| parameter_refusal(self.parameters().table(), e))?;
        } else if value.is_some() || expression.is_some() || unit.is_some() {
            changed = if value.is_none() && expression.is_none() {
                // Only a new unit: the expression stays, so a value
                // in the same kind of unit is kept (`10 mm` in
                // centimetres is 1). A unit of another kind keeps
                // the number the table shows (mitcad#3183, GitHub
                // #1105): one literal in the old unit (`0.2 mm`)
                // becomes the bare number, read in the new unit
                // (0.2 for Number, 0.2 deg); a formula stays and
                // is refused if it does not fit the new unit. The
                // number kept must leave every other parameter's
                // value (and so every feature's) as it was.
                let (expression, rewritten) = self
                    .parameters()
                    .find(&name)
                    .and_then(|id| self.parameters().get(id))
                    .map(|p| {
                        let shown = p.shown_expression();
                        let other_kind = unit.is_some_and(|new| {
                            !new.is_text() && !p.is_text() && new.dims() != p.unit().dims()
                        });
                        if other_kind && shown != p.expression() {
                            (shown, true)
                        } else {
                            (p.expression().to_owned(), false)
                        }
                    })
                    .ok_or_else(|| ApiError(format!("unknown parameter {name}")))?;
                if rewritten
                    && let Some(new) = unit
                    && let Some(moved) =
                        kept_number_moves(self.parameters().table(), &name, &expression, new)
                {
                    let shown = if new.is_unitless() {
                        "Number".to_owned()
                    } else {
                        new.to_string()
                    };
                    return Err(ApiError(format!(
                        "{name} cannot change to {shown}: {moved}"
                    )));
                }
                self.set_parameter_expression(&name, &expression, unit)
                    .map_err(|e| parameter_refusal(self.parameters().table(), e))?
            } else {
                match expression_of(value, expression)? {
                    // From the table's change set: a text parameter's
                    // value is always 0 (mitcad#758).
                    Expression::Number(value) if unit.is_none() => self
                        .set_parameter_value(&name, value)
                        .map_err(|e| parameter_refusal(self.parameters().table(), e))?,
                    Expression::Number(value) => {
                        let unit = unit.expect("checked");
                        let text = value_to_expression(value, unit);
                        self.set_parameter_expression(&name, &text, Some(unit))
                            .map_err(|e| parameter_refusal(self.parameters().table(), e))?
                    }
                    Expression::Text(text) => self
                        .set_parameter_expression(&name, &text, unit)
                        .map_err(|e| parameter_refusal(self.parameters().table(), e))?,
                }
            };
        }
        let mut moves = if edits_value {
            self.configuration_moves().to_vec()
        } else {
            Vec::new()
        };
        // The label of the command's first undo step.
        let mut first: Option<String> = None;
        let note = |doc: &Self, first: &mut Option<String>| {
            if first.is_none() && doc.undo_depth() > depth {
                *first = doc.undo_label().map(str::to_owned);
            }
        };
        note(self, &mut first);
        if let Some(comment) = comment {
            self.set_parameter_comment(&name, &comment)?;
            note(self, &mut first);
        }
        // Its group (mitcad#2180, `parameter_groups.rs`), before
        // its form properties, which may follow the group's.
        if let Some(group) = group {
            self.set_parameters_group(std::slice::from_ref(&name), &group)?;
            note(self, &mut first);
        }
        // Published (`favorite`), the form properties and a formula
        // back as the expression (mitcad#2691).
        if !form.is_empty() {
            let reset = self
                .set_parameter_form(&name, &form)
                .map_err(|e| parameter_refusal(self.parameters().table(), e))?;
            if form.use_formula {
                moves.extend(self.configuration_moves().iter().cloned());
            }
            for name in reset {
                if !changed.contains(&name) {
                    changed.push(name);
                }
            }
        }
        if self.undo_depth() > depth + 1 {
            let label = first.unwrap_or_default();
            self.merge_undo(depth, &label);
        }
        let mut answer = json!({"changed": changed});
        if !moves.is_empty() {
            // The moved options changed too.
            for m in &moves {
                if !changed.contains(&m.option) {
                    changed.push(m.option.clone());
                }
            }
            answer = json!({
                "changed": changed,
                "moves": configurations::moves_json(&moves),
            });
        }
        Ok(answer)
    }

    fn try_parameter_value(&mut self, name: &str, value: f64) -> Result<(), ApiError> {
        // The rows a refused change was asked about are the last change's.
        self.clear_asked_constraint_breaks();
        self.with_policy_checks(|doc| {
            doc.set_parameter_command(ParameterChange {
                name: name.to_owned(),
                value: Some(ValueInput::Number(value)),
                ..ParameterChange::default()
            })
        })?;
        self.settle_comments_now();
        Ok(())
    }
}
