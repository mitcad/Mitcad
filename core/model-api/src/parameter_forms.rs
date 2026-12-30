// SPDX-License-Identifier: MIT
//! Typed and published parameters and the design's form in commands and
//! queries (mitcad#2691, `mitcad_model::parameter_forms`; see
//! `reference/parameters.md`, "Typed parameters and parameter forms"): the form fields
//! of `add_parameter` and `set_parameter`, their answers in the
//! `parameters` query, and the `form` query.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::configurations::{moves_json, refused_json};
use super::prelude::*;
use mitcad_model::configurations::OptionValue;
use mitcad_model::expr::{DEFAULT_DECIMALS, Parameter, format_value};
use mitcad_model::features::ValueInput;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameter_forms::{Widget, is_by_formula};
use mitcad_model::part_options::{BrokenRule, OptionMove};
use mitcad_model::{
    Allowed, ComponentForm, Document, FieldEdit, Form, FormField, FormSection, GroupEdit,
};

/// The `form` query: the design's own form, or (mitcad#2691) an inserted
/// component's (`component`, or the component of `occurrence`), or a
/// library's component's before it is inserted (`library` and `values`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FormQuery {
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    occurrence: Option<String>,
    /// As `insert_component`'s `library`.
    #[serde(default)]
    library: Option<super::libraries::LibraryInput>,
    /// With `library`: the values to try, as `insert_component`'s
    /// `parameters`. Of the design's own form (mitcad#6708): the values to
    /// try, as the `configure` command's `values` (null: the formula).
    #[serde(default)]
    values: Option<Map<String, Value>>,
    /// With `component`: values to try instead of its own, as
    /// `set_component_parameters`' `parameters` (null: the row's value).
    #[serde(default, deserialize_with = "super::components::changed_option_values")]
    parameters: BTreeMap<String, Option<ValueInput>>,
    /// With `component`: a row of its source to try instead of its own.
    #[serde(default)]
    config: Option<String>,
}

/// The form fields of `add_parameter` and `set_parameter` as given: a
/// field left out is None, one given as `null` is `Some(Null)`.
#[derive(Debug, Default)]
pub(crate) struct FormInput {
    pub published: Option<Value>,
    /// Another name of `published`.
    pub favorite: Option<bool>,
    pub label: Option<Value>,
    pub help: Option<Value>,
    pub widget: Option<Value>,
    pub value_labels: Option<Value>,
    pub value_pictures: Option<Value>,
    pub visible_when: Option<Value>,
    pub formula: Option<Value>,
    pub reset: bool,
    /// Kept per occurrence of an inserted component.
    pub per_occurrence: Option<bool>,
}

/// A text field: a text, or `null` (cleared: `""`).
fn text(field: &str, given: Option<&Value>) -> Result<Option<String>, ApiError> {
    match given {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(String::new())),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(ApiError(format!("\"{field}\" is a text or null"))),
    }
}

/// A map of texts by value (`value_labels`, `value_pictures`): an object
/// of texts, or `null` (cleared).
fn texts(field: &str, given: Option<&Value>) -> Result<Option<BTreeMap<String, String>>, ApiError> {
    match given {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(BTreeMap::new())),
        Some(Value::Object(map)) => map
            .iter()
            .map(|(key, value)| match value {
                Value::String(text) => Ok((key.clone(), text.clone())),
                Value::Null => Ok((key.clone(), String::new())),
                _ => Err(ApiError(format!(
                    "\"{field}\": the value of {key} is not a text"
                ))),
            })
            .collect::<Result<BTreeMap<_, _>, _>>()
            .map(Some),
        Some(_) => Err(ApiError(format!(
            "\"{field}\" is an object of texts by value ({{\"'flat'\": \"Flat base\"}}) or null"
        ))),
    }
}

impl FormInput {
    /// The formula given as a text that is not empty: a formula set.
    pub fn formula_text(&self) -> Option<String> {
        match &self.formula {
            Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
            _ => None,
        }
    }

    /// The model's edit; `gives_expression` tells whether the command sets
    /// the expression too (a formula set without one becomes it).
    pub fn edit(&self, gives_expression: bool) -> Result<FieldEdit, ApiError> {
        let published = match &self.published {
            None => None,
            Some(Value::Null) => Some(None),
            Some(Value::Bool(on)) => Some(Some(*on)),
            Some(_) => return Err(ApiError("\"published\" is true, false or null".to_owned())),
        };
        let published = match (published, self.favorite) {
            (Some(published), Some(favorite)) if published != Some(favorite) => {
                return Err(ApiError(
                    "\"favorite\" is another name of \"published\": give one of them".to_owned(),
                ));
            }
            (None, Some(favorite)) => Some(Some(favorite)),
            (published, _) => published,
        };
        let widget = match &self.widget {
            None => None,
            Some(Value::Null) => Some(None),
            Some(Value::String(name)) if name.trim().is_empty() => Some(None),
            Some(Value::String(name)) => Some(Some(Widget::parse(name).ok_or_else(|| {
                ApiError(format!(
                    "\"widget\" is field, slider, checkbox, dropdown or pictures, not {name}"
                ))
            })?)),
            Some(_) => return Err(ApiError("\"widget\" is a text or null".to_owned())),
        };
        let formula = text("formula", self.formula.as_ref())?;
        Ok(FieldEdit {
            published,
            label: text("label", self.label.as_ref())?,
            help: text("help", self.help.as_ref())?,
            widget,
            value_labels: texts("value_labels", self.value_labels.as_ref())?,
            value_pictures: texts("value_pictures", self.value_pictures.as_ref())?,
            visible_when: text("visible_when", self.visible_when.as_ref())?,
            per_occurrence: self.per_occurrence,
            use_formula: self.reset
                || (!gives_expression && formula.as_ref().is_some_and(|f| !f.trim().is_empty())),
            formula,
        })
    }
}

/// A group's form fields of `set_parameter_group_properties`.
pub(crate) fn group_edit(
    label: Option<&Value>,
    help: Option<&Value>,
    icon: Option<&Value>,
    collapsed: Option<bool>,
    visible_when: Option<&Value>,
    published: Option<&Value>,
    order: Option<Vec<String>>,
) -> Result<GroupEdit, ApiError> {
    let published = match published {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::Bool(on)) => Some(Some(*on)),
        Some(_) => return Err(ApiError("\"published\" is true, false or null".to_owned())),
    };
    Ok(GroupEdit {
        label: text("label", label)?,
        help: text("help", help)?,
        icon: text("icon", icon)?,
        collapsed,
        visible_when: text("visible_when", visible_when)?,
        published,
        order,
    })
}

/// Adds a parameter's type and form fields to its `parameters` query
/// entry: `published` (on the form, as `favorite`), `type`, and when set
/// `published_own` (its own flag), `type_set` (the type set explicitly),
/// `label`, `help`, `widget`, `value_labels`, `value_pictures`,
/// `visible_when`, `formula` and `overridden`.
pub(crate) fn add_parameter_fields<K: Kernel>(doc: &Document<K>, p: &Parameter, out: &mut Value) {
    let published = doc.is_published_parameter(p.name());
    out["favorite"] = json!(published);
    out["published"] = json!(published);
    out["type"] = json!(p.value_type().as_str());
    if let Some(value_type) = p.limits().value_type {
        out["type_set"] = json!(value_type.as_str());
    }
    let Some(form) = doc.parameter_form(p.name()) else {
        return;
    };
    if let Some(own) = form.published {
        out["published_own"] = json!(own);
    }
    for (key, text) in [
        ("label", &form.label),
        ("help", &form.help),
        ("visible_when", &form.visible_when),
    ] {
        if !text.is_empty() {
            out[key] = json!(text);
        }
    }
    if let Some(widget) = form.widget {
        out["widget"] = json!(widget.as_str());
    }
    if !form.value_labels.is_empty() {
        out["value_labels"] = json!(form.value_labels);
    }
    if !form.value_pictures.is_empty() {
        out["value_pictures"] = json!(form.value_pictures);
    }
    if !form.formula.is_empty() {
        out["formula"] = json!(form.formula);
        out["overridden"] = json!(!is_by_formula(p.expression(), &form.formula));
    }
    if form.per_occurrence {
        out["per_occurrence"] = json!(true);
    }
}

fn option_value_json(value: &OptionValue) -> Value {
    match value {
        OptionValue::Number(v) => json!(v),
        OptionValue::Text(text) | OptionValue::Expression(text) => json!(text),
    }
}

/// What a field allows: a list of `{value, text, expression, label,
/// picture}`, or `{min, max, step}` (canonical units) with their `_text` and
/// `_number` in the field's unit (null where there is no bound).
fn allowed_json(field: &FormField) -> Value {
    match &field.allowed {
        Allowed::List(values) => Value::Array(
            values
                .iter()
                .map(|v| {
                    json!({
                        "value": option_value_json(&v.value),
                        "text": v.text,
                        "expression": v.expression,
                        "label": v.label,
                        "picture": v.picture,
                    })
                })
                .collect(),
        ),
        Allowed::Range { min, max, step } => {
            let text = |v: &Option<f64>| v.map(|v| format_value(v, field.unit, DEFAULT_DECIMALS));
            let number = |v: &Option<f64>| v.map(|v| field.unit.canonical_to_unit(v));
            json!({
                "min": min, "max": max, "step": step,
                "min_text": text(min), "max_text": text(max), "step_text": text(step),
                "min_number": number(min), "max_number": number(max), "step_number": number(step),
            })
        }
    }
}

fn field_json(field: &FormField) -> Value {
    json!({
        "name": field.name,
        "label": field.label,
        "help": field.help,
        "type": field.value_type.as_str(),
        "unit": field.unit.to_string(),
        "widget": field.widget.as_str(),
        "expression": field.expression,
        "value": option_value_json(&field.value),
        "text": field.text,
        "formula": field.formula,
        "overridden": field.overridden,
        "driven": field.driven,
        "option": field.option,
        "allowed": allowed_json(field),
        "restricted_by": field.restricted_by,
        "visible": field.visible,
        "warnings": field.warnings,
        "per_occurrence": field.per_occurrence,
    })
}

fn section_json(section: &FormSection) -> Value {
    json!({
        "group": section.group,
        "label": section.label,
        "help": section.help,
        "icon": section.icon,
        "collapsed": section.collapsed,
        "visible": section.visible,
        "fields": section.fields.iter().map(field_json).collect::<Vec<_>>(),
        "sections": section.sections.iter().map(section_json).collect::<Vec<_>>(),
    })
}

/// The form as the `form` query answers it.
pub(crate) fn form_json(form: &Form) -> Value {
    let rows: Vec<Value> = form
        .rows
        .iter()
        .map(|(name, designation)| json!({"name": name, "designation": designation}))
        .collect();
    json!({
        "fields": form.fields.iter().map(field_json).collect::<Vec<_>>(),
        "sections": form.sections.iter().map(section_json).collect::<Vec<_>>(),
        "rows": rows,
        "row": form.row,
        "closed": form.closed,
        "rows_by_options": form.rows_by_options,
        "problems": form.problems,
        "warnings": super::configurations::warnings_json(&form.warnings),
    })
}

/// Marks the fields of a component's form whose options are bound to this
/// design's parameters: `driven`, with `bound` true and `parameter` (the
/// expression); every other field has `bound` false and `parameter` its
/// value as written or null.
fn mark_bound(fields: &mut Value, form: &ComponentForm) {
    let Some(list) = fields.as_array_mut() else {
        return;
    };
    for field in list {
        let name = field["name"].as_str().unwrap_or_default().to_owned();
        let bound = form.bound.contains(&name);
        field["bound"] = json!(bound);
        field["parameter"] = json!(form.parameters.get(&name));
        if bound {
            field["driven"] = json!(true);
        }
    }
}

fn mark_sections(sections: &mut Value, form: &ComponentForm) {
    let Some(list) = sections.as_array_mut() else {
        return;
    };
    for section in list {
        mark_bound(&mut section["fields"], form);
        mark_sections(&mut section["sections"], form);
    }
}

/// The form of a component, or of a library's component: the source's
/// form in its values, its bound fields marked, and `parameters`,
/// `config`, `row` (the row its values match), `designation`, `error`,
/// `moves` and `refused`.
fn component_form_json(form: &ComponentForm) -> Value {
    let mut value = form_json(&form.form);
    mark_bound(&mut value["fields"], form);
    mark_sections(&mut value["sections"], form);
    value["row"] = json!(form.row);
    value["parameters"] = json!(form.parameters);
    value["config"] = json!(form.config);
    value["designation"] = json!(form.designation);
    value["error"] = json!(form.error);
    value["moves"] = json!(form.moves.iter().map(OptionMove::json).collect::<Vec<_>>());
    value["refused"] = form.refused.as_ref().map_or(Value::Null, BrokenRule::json);
    // Its threads (mitcad#6716), as the `configure` answers give them.
    value["threads"] = json!(form.threads.any);
    value["modeled_threads"] = form.threads.choice_json(form.modeled_threads);
    value
}

/// The design's own form with `values` tried (mitcad#6708), as `configure`
/// takes them: the form they would give, with the cascade's `moves` and the
/// rule that refuses them (`refused`, or null). Nothing changes.
fn tried_form_json<K: Kernel>(
    doc: &Document<K>,
    values: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let (values, resets) = doc.option_values(values)?;
    let tried = doc.form_trying(&values, &resets)?;
    let mut value = form_json(&tried.form);
    value["moves"] = moves_json(&tried.moves);
    value["refused"] = refused_json(tried.refused.as_ref());
    Ok(value)
}

/// The `form` query: of the design (with `values` tried when given), of an
/// inserted component (`component`, or `occurrence`'s, with `variants`), or
/// of a library's component before it is inserted (`library` with `values`,
/// and its `library`, `rev` and `component`).
pub(crate) fn query<K: Kernel>(doc: &Document<K>, query: &FormQuery) -> Result<Value, ApiError> {
    if let Some(library) = &query.library {
        if query.component.is_some()
            || query.occurrence.is_some()
            || !query.parameters.is_empty()
            || query.config.is_some()
        {
            return Err(ApiError(
                "form: a library's component is not inserted yet; component, occurrence, \
                 parameters and config are for an inserted one"
                    .to_owned(),
            ));
        }
        let part = library.clone().part();
        let values = match &query.values {
            Some(values) => super::components::option_values(Value::Object(values.clone()))
                .map_err(|e| ApiError(format!("form: values: {e}")))?
                .unwrap_or_default(),
            None => BTreeMap::new(),
        };
        let form = doc.library_form(&part, &values)?;
        let mut value = component_form_json(&form);
        if let Some(record) = &form.library {
            value["library"] = json!(record.library);
            value["rev"] = json!(record.rev);
            value["component"] = json!(record.component);
        }
        return Ok(value);
    }
    if query.values.is_some() && (query.component.is_some() || query.occurrence.is_some()) {
        return Err(ApiError(
            "form: values are tried on the design's own form or a library's component \
             (library); an inserted component's are tried with parameters"
                .to_owned(),
        ));
    }
    let component = match (&query.component, &query.occurrence) {
        (Some(component), _) => Some(doc.component_ref(component)?),
        (None, Some(occurrence)) => {
            let occurrence = doc.occurrence_ref(occurrence)?;
            doc.assembly().occurrence(occurrence).map(|o| o.component)
        }
        (None, None) => None,
    };
    let Some(component) = component else {
        if !query.parameters.is_empty() || query.config.is_some() {
            return Err(ApiError(
                "form: parameters and config are tried on an inserted component (component); \
                 the design's own form takes values"
                    .to_owned(),
            ));
        }
        return match &query.values {
            Some(values) => tried_form_json(doc, values),
            None => Ok(form_json(&doc.form())),
        };
    };
    let form = doc.component_form_trying(component, &query.parameters, query.config.as_deref())?;
    let mut value = component_form_json(&form);
    value["component"] = json!(component);
    value["name"] = json!(doc.assembly().name(component));
    value["variants"] = json!(form.variants);
    // As the `configure` answer gives it (mitcad#7715).
    if query.parameters.is_empty() && query.config.is_none() {
        super::mounts::tell_cosmetic_threads(&mut value, doc.cosmetic_threads(component)?);
    }
    Ok(value)
}
