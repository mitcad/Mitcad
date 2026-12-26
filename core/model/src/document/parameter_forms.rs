// SPDX-License-Identifier: MIT
//! Typed and published parameters and the design's form (mitcad#2691,
//! `docs/parameter-forms.md`, `crate::parameter_forms`).
//!
//! - A parameter's form properties are set with `set_parameter` (one undo
//!   step, [`Document::set_parameter_form`]); a group's with
//!   `set_parameter_group_properties` and `order_parameter_group`. None of
//!   them recomputes, except a formula put back as the expression.
//! - `published` is a user parameter's own flag, else its group's, else
//!   its parent group's; the top level is not published
//!   ([`DocState::is_published`]). A model parameter is never published by
//!   a command; one starred before (a favourite of an older file) keeps its
//!   star for the Favorite Parameters card, but is not on the form.
//! - Conditions (`visible_when`) and formulas are expressions: renames
//!   rewrite them, and a parameter or a table they use cannot be deleted.
//! - [`DocState::form`] is the form as data: the sections, the fields,
//!   the values the configuration allows, the rows and the problems. It
//!   reads the state only, so a component's form can later be made from
//!   its source design's state with the component's values set.

use std::collections::{BTreeMap, BTreeSet};

use super::bindings::holds;
use super::{DocState, Document, ModelError, invalid};
use crate::configurations::{
    ConfigurationMove, Domain, DomainValue, OptionReport, OptionValue, RuleViolation, RuleWarning,
};
use crate::expr::{
    DEFAULT_DECIMALS, Expr, ParamKind, ParamType, Unit, Value, format_value, replace_references,
    text_literal, value_to_expression,
};
use crate::kernel::Kernel;
use crate::parameter_forms::{
    FieldProperties, GroupProperties, Widget, default_label, is_by_formula, kept_expression,
    ordered,
};
use crate::parameter_groups::{group_name, group_path, parent_path};
use crate::parameters::{ParamId, Parameter, ParameterError};

/// What `set_parameter` changes of a parameter's form properties; a field
/// left None keeps its value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldEdit {
    /// `Some(None)`: as its group.
    pub published: Option<Option<bool>>,
    pub label: Option<String>,
    pub help: Option<String>,
    /// `Some(None)`: its type's default.
    pub widget: Option<Option<Widget>>,
    pub value_labels: Option<BTreeMap<String, String>>,
    pub value_pictures: Option<BTreeMap<String, String>>,
    pub visible_when: Option<String>,
    pub formula: Option<String>,
    /// Kept per occurrence of an inserted component ("Per-occurrence
    /// options").
    pub per_occurrence: Option<bool>,
    /// Puts the formula (the new one, else its own) as the expression:
    /// `reset`, and a formula set without an expression.
    pub use_formula: bool,
}

impl FieldEdit {
    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What `set_parameter_group_properties` changes of a group's form
/// properties; a field left None keeps its value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroupEdit {
    pub label: Option<String>,
    pub help: Option<String>,
    pub icon: Option<String>,
    pub collapsed: Option<bool>,
    pub visible_when: Option<String>,
    /// `Some(None)`: as its parent group.
    pub published: Option<Option<bool>>,
    /// Its own parameters in form order, by name.
    pub order: Option<Vec<String>>,
}

/// The values a field allows.
#[derive(Debug, Clone, PartialEq)]
pub enum Allowed {
    /// One of these.
    List(Vec<AllowedValue>),
    /// Between `min` and `max` on steps of `step` (canonical units; a
    /// bound left out when None).
    Range {
        min: Option<f64>,
        max: Option<f64>,
        step: Option<f64>,
    },
}

/// An allowed value of a field.
#[derive(Debug, Clone, PartialEq)]
pub struct AllowedValue {
    /// A number in canonical units, or a text.
    pub value: OptionValue,
    /// For people: `300 mm`, `flat`.
    pub text: String,
    /// The constant that chooses it.
    pub expression: String,
    /// Its label (`value_labels`), else its text.
    pub label: String,
    /// Its picture (`value_pictures`); empty: none.
    pub picture: String,
}

/// A field of the form: a published user parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    pub name: String,
    pub label: String,
    pub help: String,
    pub value_type: ParamType,
    pub unit: Unit,
    pub widget: Widget,
    pub expression: String,
    /// A number in canonical units, or a text.
    pub value: OptionValue,
    pub text: String,
    /// Its formula, when it has one.
    pub formula: Option<String>,
    /// It has a formula and its expression is another.
    pub overridden: bool,
    /// Its expression is a formula that is not its formula default: the
    /// form shows it read-only.
    pub driven: bool,
    /// An option of the configurations.
    pub option: bool,
    pub allowed: Allowed,
    /// The rules that narrow an option now.
    pub restricted_by: Vec<String>,
    /// Its condition holds and its section is shown.
    pub visible: bool,
    /// The messages of the rule warnings whose `when` names it
    /// (mitcad#2691; all of them are also [`Form::warnings`]).
    pub warnings: Vec<String>,
    /// Kept per occurrence of an inserted component ("Per-occurrence
    /// options"): set with `set_occurrence_parameters`.
    pub per_occurrence: bool,
}

/// A section of the form: a parameter group with a published parameter in
/// it or in a subgroup.
#[derive(Debug, Clone, PartialEq)]
pub struct FormSection {
    /// The group's path.
    pub group: String,
    pub label: String,
    pub help: String,
    pub icon: String,
    pub collapsed: bool,
    /// Its condition and its parent sections' hold.
    pub visible: bool,
    pub fields: Vec<FormField>,
    pub sections: Vec<FormSection>,
}

/// The design's form ([`DocState::form`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Form {
    /// The published parameters of no group.
    pub fields: Vec<FormField>,
    pub sections: Vec<FormSection>,
    /// The configuration rows (presets) with their designations.
    pub rows: Vec<(String, Option<String>)>,
    /// The row the values match.
    pub row: Option<String>,
    /// Only these rows (mitcad#2691): the rows are the only combinations.
    pub closed: bool,
    /// The options' values choose the row
    /// ([`crate::configurations::Configurations::rows_by_options`]): the
    /// form shows the row, it offers no chooser of its own.
    pub rows_by_options: bool,
    /// What is wrong, in words: the configuration's problems, conditions
    /// that cannot be worked out, widgets that do not fit.
    pub problems: Vec<String>,
    /// The warnings of the rules that apply (`warn`, mitcad#2691): the
    /// values are allowed, but worth a warning. Apart from the problems.
    pub warnings: Vec<RuleWarning>,
}

/// The design's form with values tried ([`Document::form_trying`],
/// mitcad#6708).
#[derive(Debug, Clone, PartialEq)]
pub struct TriedForm {
    pub form: Form,
    /// The options the cascade moves for the values.
    pub moves: Vec<ConfigurationMove>,
    /// The rule that refuses the values: the `configure` command with them
    /// would change nothing.
    pub refused: Option<RuleViolation>,
}

/// Whether two values are the same: numbers within rounding.
fn same_value(a: &OptionValue, b: &OptionValue) -> bool {
    match (a, b) {
        (OptionValue::Number(x), OptionValue::Number(y)) => {
            (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0)
        }
        (OptionValue::Text(x), OptionValue::Text(y)) => x == y,
        _ => false,
    }
}

/// The text a value is keyed to (a label or a picture).
fn keyed_text(keyed: &[(OptionValue, String)], value: &OptionValue) -> Option<String> {
    keyed
        .iter()
        .find(|(v, _)| same_value(v, value))
        .map(|(_, text)| text.clone())
}

/// An allowed value of a parameter's own list.
fn own_allowed(value: &Value, unit: Unit) -> DomainValue {
    match value {
        Value::Number(q) => DomainValue {
            value: OptionValue::Number(q.value),
            text: format_value(q.value, unit, DEFAULT_DECIMALS),
            expression: value_to_expression(q.value, unit),
        },
        Value::Text(text) => DomainValue {
            value: OptionValue::Text(text.clone()),
            text: text.clone(),
            expression: text_literal(text),
        },
    }
}

impl DocState {
    /// Whether a parameter is published (on the form): a user parameter's
    /// own flag, else its group's, else its parent group's; the top level
    /// is not. A model parameter only by a star of an older file.
    pub fn is_published(&self, id: ParamId) -> bool {
        let Some(p) = self.parameters.get(id) else {
            return false;
        };
        let own = self.parameter_forms.get(&id).and_then(|f| f.published);
        if p.kind() != ParamKind::User {
            return own == Some(true);
        }
        if let Some(own) = own {
            return own;
        }
        let mut path = self.parameter_groups.group_of(id).unwrap_or_default();
        while !path.is_empty() {
            if let Some(published) = self
                .parameter_groups
                .properties(path)
                .and_then(|g| g.published)
            {
                return published;
            }
            path = parent_path(path);
        }
        false
    }

    /// Runs `edit` on every condition and formula of the form.
    pub(crate) fn edit_form_texts(&mut self, mut edit: impl FnMut(&mut String)) {
        for field in self.parameter_forms.values_mut() {
            field.edit_expressions(&mut edit);
        }
        let paths: Vec<String> = self
            .parameter_groups
            .all_properties()
            .iter()
            .filter(|(_, g)| !g.visible_when.is_empty())
            .map(|(path, _)| path.clone())
            .collect();
        for path in paths {
            let mut properties = self
                .parameter_groups
                .properties(&path)
                .cloned()
                .unwrap_or_default();
            edit(&mut properties.visible_when);
            self.parameter_groups.set_properties(&path, properties);
        }
    }

    /// Rewrites the form's references to a renamed parameter.
    pub(crate) fn rename_in_parameter_forms(&mut self, old: &str, new: &str) {
        self.edit_form_texts(|text| {
            if let Ok(expr) = Expr::parse(text)
                && expr.references().contains(&old)
            {
                *text = replace_references(text, &expr, old, new);
            }
        });
    }

    /// The parameters the form's conditions and formulas use: kept when
    /// their feature is deleted.
    pub(crate) fn form_param_ids(&self) -> BTreeSet<ParamId> {
        let texts = self
            .parameter_forms
            .values()
            .flat_map(FieldProperties::expressions)
            .chain(
                self.parameter_groups
                    .all_properties()
                    .values()
                    .map(|g| g.visible_when.as_str()),
            );
        Self::expression_parameters(texts)
            .iter()
            .filter_map(|name| self.parameters.find(name))
            .collect()
    }

    /// What of the form uses a parameter, for refusing its delete: `the
    /// condition of the field Hole_size`, `the formula of Wall`, `the
    /// condition of the section Holes`. A parameter's own condition is
    /// left out.
    #[doc(hidden)]
    pub fn form_users(&self, name: &str) -> Vec<String> {
        self.form_users_where(Some(name), &|expr| expr.references().contains(&name))
    }

    /// The conditions and formulas of the form for which `uses` holds, in
    /// words, as [`DocState::form_users`] names them; those of the parameter
    /// `but` are left out.
    pub(super) fn form_users_where(
        &self,
        but: Option<&str>,
        uses: &dyn Fn(&Expr) -> bool,
    ) -> Vec<String> {
        let by_expression = uses;
        let uses = |text: &str| {
            !text.is_empty() && Expr::parse(text).is_ok_and(|expr| by_expression(&expr))
        };
        let mut users = Vec::new();
        for (id, field) in &self.parameter_forms {
            let owner = self.parameters.name(*id);
            if but == Some(owner.as_str()) {
                continue;
            }
            if uses(field.visible_when.as_str()) {
                users.push(format!("the condition of the field {owner}"));
            }
            if uses(field.formula.as_str()) {
                users.push(format!("the formula of {owner}"));
            }
        }
        for (path, group) in self.parameter_groups.all_properties() {
            if uses(group.visible_when.as_str()) {
                users.push(format!("the condition of the section {path}"));
            }
        }
        users
    }

    /// A condition as kept: refused when it cannot be worked out or gives
    /// a text; `""` for none.
    fn checked_condition(&self, text: &str, whose: &str) -> Result<String, ModelError> {
        let text = kept_expression(text);
        if !text.is_empty() {
            holds(self, &text).map_err(|e| invalid(format!("the condition of {whose}: {e}")))?;
        }
        Ok(text)
    }

    /// The design's form: its sections in the groups' order, its fields
    /// in each group's order, what each allows and whether it is shown.
    pub fn form(&self) -> Form {
        let mut form = Form::default();
        let table = &self.configurations;
        let reports: BTreeMap<String, OptionReport> = match table.option_reports(&self.parameters) {
            Ok(list) => list.into_iter().map(|r| (r.name.clone(), r)).collect(),
            Err(problem) => {
                form.problems.push(problem);
                BTreeMap::new()
            }
        };
        form.problems.extend(table.problems(&self.parameters));
        for violation in table.violations(&self.parameters).unwrap_or_default() {
            let text = violation.text();
            if !form.problems.contains(&text) {
                form.problems.push(text);
            }
        }
        form.rows = table
            .rows
            .iter()
            .map(|row| (row.name.clone(), row.designation.clone()))
            .collect();
        form.row = table
            .matching_row(&self.parameters)
            .map(|row| row.name.clone());
        form.closed = table.closed;
        form.rows_by_options = table.rows_by_options();
        form.warnings = table.warnings(&self.parameters);
        let warnings = form.warnings.clone();
        let mut builder = FormBuilder {
            state: self,
            reports: &reports,
            warnings: &warnings,
            problems: Vec::new(),
        };
        let top: Vec<ParamId> = self
            .parameters
            .iter()
            .filter(|p| {
                p.kind() == ParamKind::User && self.parameter_groups.group_of(p.id()).is_none()
            })
            .map(Parameter::id)
            .collect();
        let order = self
            .parameter_groups
            .properties("")
            .map(|g| g.order.as_slice())
            .unwrap_or_default();
        form.fields = builder.fields(&ordered(&top, order), true);
        form.sections = self
            .parameter_groups
            .subgroups("")
            .into_iter()
            .filter_map(|path| builder.section(path, true))
            .collect();
        form.problems.extend(builder.problems);
        form
    }
}

/// Builds the form's sections and fields, collecting the problems.
struct FormBuilder<'a> {
    state: &'a DocState,
    reports: &'a BTreeMap<String, OptionReport>,
    /// The rules' warnings, shown also on the fields their `when` names.
    warnings: &'a [RuleWarning],
    problems: Vec<String>,
}

impl FormBuilder<'_> {
    /// Whether a condition holds; one that cannot be worked out counts as
    /// holding, with a problem.
    fn condition_holds(&mut self, text: &str, whose: &str) -> bool {
        if text.is_empty() {
            return true;
        }
        holds(self.state, text).unwrap_or_else(|e| {
            self.problems.push(format!(
                "the condition of {whose} cannot be worked out: {e}"
            ));
            true
        })
    }

    /// The section of a group, None when no published parameter is in it
    /// or in its subgroups.
    fn section(&mut self, path: &str, shown: bool) -> Option<FormSection> {
        let state = self.state;
        let groups = &state.parameter_groups;
        let properties = groups.properties(path).cloned().unwrap_or_default();
        let whose = format!("the section {path}");
        let visible = shown && self.condition_holds(&properties.visible_when, &whose);
        let members = groups.members_of(path);
        let subgroups: Vec<String> = groups
            .subgroups(path)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let fields = self.fields(&ordered(&members, &properties.order), visible);
        let sections: Vec<FormSection> = subgroups
            .iter()
            .filter_map(|child| self.section(child, visible))
            .collect();
        if fields.is_empty() && sections.is_empty() {
            return None;
        }
        let GroupProperties {
            label,
            help,
            icon,
            collapsed,
            ..
        } = properties;
        Some(FormSection {
            group: path.to_owned(),
            label: if label.is_empty() {
                group_name(path).to_owned()
            } else {
                label
            },
            help,
            icon,
            collapsed,
            visible,
            fields,
            sections,
        })
    }

    /// The fields of the published ones of `ids`, in that order.
    fn fields(&mut self, ids: &[ParamId], shown: bool) -> Vec<FormField> {
        let state = self.state;
        ids.iter()
            .filter(|id| state.is_published(**id))
            .filter_map(|id| self.field(*id, shown))
            .collect()
    }

    /// The field of a user parameter.
    fn field(&mut self, id: ParamId, shown: bool) -> Option<FormField> {
        let state = self.state;
        let p = state.parameters.get(id)?;
        if p.kind() != ParamKind::User {
            return None;
        }
        let name = p.name().to_owned();
        let properties = state.parameter_forms.get(&id).cloned().unwrap_or_default();
        let value_type = p.value_type();
        let bounds = p.bounds();
        let ranged = bounds.min.is_some() && bounds.max.is_some();
        let widget = match properties.widget {
            Some(widget) => match widget.check(value_type, ranged) {
                Ok(()) => widget,
                Err(why) => {
                    let default = Widget::default_for(value_type);
                    self.problems
                        .push(format!("{name}: {why}; it shows as a {}", default.as_str()));
                    default
                }
            },
            None => Widget::default_for(value_type),
        };
        let whose = format!("the field {name}");
        let visible = shown && self.condition_holds(&properties.visible_when, &whose);
        let option = state.configurations.is_option(&name);
        let reports = self.reports;
        let report = reports.get(&name).filter(|_| option);
        let (domain, restricted_by) = match report {
            Some(report) => (report.allowed.clone(), report.restricted_by.clone()),
            None => (
                match p.allowed_values() {
                    Some(values) => {
                        Domain::List(values.iter().map(|v| own_allowed(v, p.unit())).collect())
                    }
                    None => Domain::Range {
                        min: bounds.min,
                        max: bounds.max,
                        step: bounds.step,
                    },
                },
                Vec::new(),
            ),
        };
        let allowed = match domain {
            Domain::Free => Allowed::Range {
                min: None,
                max: None,
                step: None,
            },
            Domain::Range { min, max, step } => Allowed::Range { min, max, step },
            Domain::List(values) => {
                let labels = self.keyed(p, &properties.value_labels);
                let pictures = self.keyed(p, &properties.value_pictures);
                Allowed::List(
                    values
                        .into_iter()
                        .map(|v| AllowedValue {
                            label: keyed_text(&labels, &v.value).unwrap_or_else(|| v.text.clone()),
                            picture: keyed_text(&pictures, &v.value).unwrap_or_default(),
                            value: v.value,
                            text: v.text,
                            expression: v.expression,
                        })
                        .collect(),
                )
            }
        };
        let formula = (!properties.formula.is_empty()).then(|| properties.formula.clone());
        let by_formula = is_by_formula(p.expression(), &properties.formula);
        let warnings = self
            .warnings
            .iter()
            .filter(|w| w.parameters.contains(&name))
            .map(|w| w.message.clone())
            .collect();
        Some(FormField {
            label: if properties.label.is_empty() {
                default_label(&name)
            } else {
                properties.label.clone()
            },
            help: properties.help.clone(),
            value_type,
            unit: p.unit(),
            widget,
            expression: p.expression().to_owned(),
            value: match p.text() {
                Some(text) => OptionValue::Text(text.to_owned()),
                None => OptionValue::Number(p.value()),
            },
            text: p.formatted_value(DEFAULT_DECIMALS),
            overridden: formula.is_some() && !by_formula,
            formula,
            driven: !p.expr().is_constant() && !by_formula,
            option,
            allowed,
            restricted_by,
            visible,
            warnings,
            per_occurrence: properties.per_occurrence,
            name,
        })
    }

    /// The values of a map keyed by values' expressions (`value_labels`,
    /// `value_pictures`), worked out in the parameter's unit; a key that
    /// cannot be is a problem.
    fn keyed(
        &mut self,
        p: &Parameter,
        map: &BTreeMap<String, String>,
    ) -> Vec<(OptionValue, String)> {
        let state = self.state;
        let table = state.parameters.table();
        let mut out = Vec::with_capacity(map.len());
        for (key, text) in map {
            let value = if p.is_text() {
                table.evaluate_text(key).map(OptionValue::Text)
            } else {
                table
                    .evaluate(key, p.unit())
                    .map(|q| OptionValue::Number(q.value))
            };
            match value {
                Ok(value) => out.push((value, text.clone())),
                Err(e) => self.problems.push(format!(
                    "{}: the value {key} cannot be worked out: {e}",
                    p.name()
                )),
            }
        }
        out
    }
}

/// A name list as given, each a user parameter of `group` (`""`: of no
/// group), in that order.
fn group_members(
    state: &DocState,
    names: &[String],
    group: &str,
) -> Result<Vec<ParamId>, ModelError> {
    let mut ids = Vec::with_capacity(names.len());
    for name in names {
        let id = state
            .parameters
            .find(name.trim())
            .ok_or_else(|| ParameterError::Unknown(name.clone()))?;
        let user = state
            .parameters
            .get(id)
            .is_some_and(|p| p.kind() == ParamKind::User);
        let own = state.parameter_groups.group_of(id).unwrap_or_default();
        if !user || own != group {
            return Err(invalid(if group.is_empty() {
                format!("{name} is not a user parameter of no group")
            } else {
                format!("{name} is not in the parameter group {group}")
            }));
        }
        if ids.contains(&id) {
            return Err(invalid(format!("{name} is listed twice")));
        }
        ids.push(id);
    }
    Ok(ids)
}

/// A map of value labels or pictures as kept: keys as expressions are
/// kept, empty texts left out.
fn kept_map(map: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    map.iter()
        .map(|(key, text)| (kept_expression(key), text.trim().to_owned()))
        .filter(|(key, text)| !key.is_empty() && !text.is_empty())
        .collect()
}

impl<K: Kernel> Document<K> {
    /// A parameter's own form properties (mitcad#2691); None without any.
    pub fn parameter_form(&self, name: &str) -> Option<&FieldProperties> {
        let id = self.state.parameters.find(name)?;
        self.state.parameter_forms.get(&id)
    }

    /// Whether a parameter is published ([`DocState::is_published`]).
    pub fn is_published_parameter(&self, name: &str) -> bool {
        self.state
            .parameters
            .find(name)
            .is_some_and(|id| self.state.is_published(id))
    }

    /// The design's form ([`DocState::form`]).
    pub fn form(&self) -> Form {
        self.state.form()
    }

    /// Changes a parameter's form properties (`set_parameter`'s
    /// `published`, `label`, `help`, `widget`, `value_labels`,
    /// `value_pictures`, `visible_when`, `formula` and `reset`) as one
    /// undo step: `Publish Width`, `Reset Wall to its Formula`, `Edit Form
    /// of Width`. Nothing changed is no step. Returns the parameters whose
    /// values changed (a formula put back as the expression).
    ///
    /// Refused: a model parameter published or given any other property
    /// (it may only be unpublished), a widget that does not fit its type, a
    /// condition that cannot be worked out or gives a text, a formula that
    /// uses the parameter itself or cannot be its expression, and a reset
    /// without a formula.
    pub fn set_parameter_form(
        &mut self,
        name: &str,
        edit: &FieldEdit,
    ) -> Result<Vec<String>, ModelError> {
        let id = self.param_id(name)?;
        if edit.is_empty() {
            return Ok(Vec::new());
        }
        let p = self.state.parameters.get(id).expect("found");
        let user = p.kind() == ParamKind::User;
        let before = self
            .state
            .parameter_forms
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let mut props = before.clone();
        if let Some(published) = edit.published {
            if published == Some(true) && !user {
                return Err(invalid(format!(
                    "{name} is not a user parameter: only user parameters are published (a \
                     user parameter that drives it can be)"
                )));
            }
            props.published = published;
        }
        let only_published = *edit
            == FieldEdit {
                published: edit.published,
                ..FieldEdit::default()
            };
        if !user && !only_published {
            return Err(invalid(format!(
                "{name} is not a user parameter: only user parameters are on the form"
            )));
        }
        if let Some(label) = &edit.label {
            label.trim().clone_into(&mut props.label);
        }
        if let Some(help) = &edit.help {
            help.trim().clone_into(&mut props.help);
        }
        if let Some(per_occurrence) = edit.per_occurrence {
            props.per_occurrence = per_occurrence;
        }
        if let Some(widget) = edit.widget {
            props.widget = widget;
            if let Some(widget) = widget {
                let bounds = p.bounds();
                widget
                    .check(p.value_type(), bounds.min.is_some() && bounds.max.is_some())
                    .map_err(|why| invalid(format!("{name}: {why}")))?;
            }
        }
        if let Some(map) = &edit.value_labels {
            props.value_labels = kept_map(map);
        }
        if let Some(map) = &edit.value_pictures {
            props.value_pictures = kept_map(map);
        }
        if let Some(text) = &edit.visible_when {
            props.visible_when = self.state.checked_condition(text, name)?;
        }
        if let Some(text) = &edit.formula {
            let formula = kept_expression(text);
            if !formula.is_empty() {
                let expr = Expr::parse(&formula)
                    .map_err(|e| invalid(format!("the formula of {name}: {e}")))?;
                if expr.references().contains(&name) {
                    return Err(invalid(format!("the formula of {name} uses {name} itself")));
                }
                self.state
                    .parameters
                    .table()
                    .try_expression(id, &formula)
                    .map_err(|e| ModelError::from(ParameterError::from(e)))?;
            }
            props.formula = formula;
        }
        let expression = if edit.use_formula {
            if props.formula.is_empty() {
                return Err(invalid(format!("{name} has no formula to go back to")));
            }
            Some(props.formula.clone()).filter(|f| !is_by_formula(p.expression(), f))
        } else {
            None
        };
        if props == before && expression.is_none() {
            return Ok(Vec::new());
        }
        let label = if only_published {
            match props.published {
                Some(true) => format!("Publish {name}"),
                Some(false) => format!("Unpublish {name}"),
                None => format!("Publish {name} as its Group"),
            }
        } else if props == before {
            format!("Reset {name} to its Formula")
        } else {
            format!("Edit Form of {name}")
        };
        let unit = p.unit();
        self.apply_with(|state| {
            let mut names = Vec::new();
            if let Some(expression) = &expression {
                let changed = state.parameters.update(id, expression, unit)?;
                names = changed
                    .iter()
                    .map(|id| state.parameters.name(*id))
                    .collect();
            }
            if props.is_empty() {
                state.parameter_forms.remove(&id);
            } else {
                state.parameter_forms.insert(id, props);
            }
            let recompute = !names.is_empty();
            Ok((label, names, recompute))
        })
    }

    /// Changes a parameter group's form properties
    /// (`set_parameter_group_properties`), `Edit Parameter Group Size`:
    /// one undo step that recomputes nothing; nothing changed is no step.
    /// Refused: a group that does not exist, a condition that cannot be
    /// worked out, and an order naming a parameter that is not the group's
    /// own. Returns the group's path.
    pub fn set_parameter_group_properties(
        &mut self,
        group: &str,
        edit: &GroupEdit,
    ) -> Result<String, ModelError> {
        let path = group_path(group).map_err(invalid)?;
        if path.is_empty() {
            return Err(invalid("the group name is empty"));
        }
        if !self.state.parameter_groups.contains(&path) {
            return Err(invalid(format!("there is no parameter group {path}")));
        }
        let before = self
            .state
            .parameter_groups
            .properties(&path)
            .cloned()
            .unwrap_or_default();
        let mut props = before.clone();
        for (given, field) in [
            (&edit.label, &mut props.label),
            (&edit.help, &mut props.help),
            (&edit.icon, &mut props.icon),
        ] {
            if let Some(text) = given {
                text.trim().clone_into(field);
            }
        }
        if let Some(collapsed) = edit.collapsed {
            props.collapsed = collapsed;
        }
        if let Some(text) = &edit.visible_when {
            props.visible_when = self
                .state
                .checked_condition(text, &format!("the section {path}"))?;
        }
        if let Some(published) = edit.published {
            props.published = published;
        }
        if let Some(names) = &edit.order {
            props.order = group_members(&self.state, names, &path)?;
        }
        if props == before {
            return Ok(path);
        }
        self.apply_with(|state| {
            state.parameter_groups.set_properties(&path, props);
            Ok((format!("Edit Parameter Group {path}"), path.clone(), false))
        })
    }

    /// Puts a group's own parameters and/or its subgroups (by their own
    /// names) in a new form order (`order_parameter_group`); `""` is the
    /// top level: the parameters of no group and the groups at the top.
    /// Those not listed follow in their order. One undo step that
    /// recomputes nothing, `Order Parameter Group Size`; the same order is
    /// no step. Returns the group's path.
    pub fn order_parameter_group(
        &mut self,
        group: &str,
        parameters: Option<&[String]>,
        subgroups: Option<&[String]>,
    ) -> Result<String, ModelError> {
        let path = group_path(group).map_err(invalid)?;
        if !path.is_empty() && !self.state.parameter_groups.contains(&path) {
            return Err(invalid(format!("there is no parameter group {path}")));
        }
        if parameters.is_none() && subgroups.is_none() {
            return Err(invalid(
                "give the parameters or the subgroups in their order",
            ));
        }
        let mut groups = self.state.parameter_groups.clone();
        if let Some(names) = parameters {
            let mut props = groups.properties(&path).cloned().unwrap_or_default();
            props.order = group_members(&self.state, names, &path)?;
            groups.set_properties(&path, props);
        }
        if let Some(names) = subgroups {
            groups.order_subgroups(&path, names).map_err(invalid)?;
        }
        if groups == self.state.parameter_groups {
            return Ok(path);
        }
        let label = if path.is_empty() {
            "Order User Parameters".to_owned()
        } else {
            format!("Order Parameter Group {path}")
        };
        self.apply_with(|state| {
            state.parameter_groups = groups;
            Ok((label, path.clone(), false))
        })
    }
}
