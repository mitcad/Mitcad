// SPDX-License-Identifier: MIT
//! Property forms (mitcad#3247): named, reusable forms that fill in typed
//! properties ([`crate::properties`]) the same way on every component.
//!
//! A form is an ordered list of fields. Each field writes one property,
//! named by its set and key, with an editor: text, a number, yes/no or one
//! of fixed choices, and since mitcad#5675 every type Add Property offers
//! (a whole number, a length, an area, a volume, a mass, an angle, a date,
//! one of the design's own types), which makes a property of that type
//! when the owner has none; it may have a default (shown when the owner
//! has no value yet) and be required. A forms file is written as version 2
//! only when a field has one of the editors of mitcad#5675, else as
//! version 1, which older MitCad versions read. The design keeps its forms
//! (`DocState::property_forms`, the file's `property_forms`); a forms
//! file (the `property_forms` query's `file`, read by
//! `import_property_forms`) takes them to another design.
//!
//! Applying a form writes ordinary typed property values (`set_property`
//! and `remove_property` underneath): it checks every field first, so a
//! blank required field or a value that does not fit refuses the whole
//! form, then writes only the values that differ from what the owner
//! shows, as one undo step. Required fields are a rule of the form, not
//! of the properties: `set_property` itself never asks for them.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::properties::ShownProperty;
use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;
use crate::properties::{
    BaseType, PropertyOwner, PropertyValue, Source, check_key, check_set_name, format_value,
    parameter_reference, same_name,
};

/// What a forms file says it is (`format`), and its version.
pub const FORMS_FILE_FORMAT: &str = "mitcad-property-forms";
pub const FORMS_FILE_VERSION: u64 = 2;
/// The version of a forms file whose fields use only the editors of
/// version 1 (text, number, yes/no, choice): written so, older MitCad
/// versions read it as before (mitcad#5675).
const FORMS_FILE_FIRST_VERSION: u64 = 1;

/// How a field is edited, and so what its value is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormEditor {
    /// Any text, kept as typed (a material number's leading zeros too).
    Text,
    /// A number, in the property's unit when it is a quantity.
    Number,
    /// Yes or no.
    YesNo,
    /// One of the field's choices.
    Choice,
    // The property types Add Property offers (mitcad#5675): a field with
    // one of them makes a property of that type when the owner has none,
    // and reads its value as Add Property does.
    /// A whole number.
    Integer,
    /// A length: a number in the design's length unit, a value with its
    /// unit, or `{param:Name}` of a length parameter.
    Length,
    /// An area, as a length.
    Area,
    /// A volume, as a length.
    Volume,
    /// A mass: a number in the design's mass unit or a value with its
    /// unit.
    Mass,
    /// An angle, as a length.
    Angle,
    /// A date, `YYYY-MM-DD`.
    Date,
    /// One of the design's own types, named by the field's `own_type`.
    OwnType,
}

impl FormEditor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::YesNo => "yes_no",
            Self::Choice => "choice",
            Self::Integer => "integer",
            Self::Length => "length",
            Self::Area => "area",
            Self::Volume => "volume",
            Self::Mass => "mass",
            Self::Angle => "angle",
            Self::Date => "date",
            Self::OwnType => "own_type",
        }
    }

    /// The standard type a field of this editor writes when the owner has
    /// no property it fits (none: an own type's field, the field's type).
    fn base(self) -> Option<BaseType> {
        Some(match self {
            Self::Text | Self::Choice => BaseType::Text,
            Self::Number => BaseType::Number,
            Self::YesNo => BaseType::Boolean,
            Self::Integer => BaseType::Integer,
            Self::Length => BaseType::Length,
            Self::Area => BaseType::Area,
            Self::Volume => BaseType::Volume,
            Self::Mass => BaseType::Mass,
            Self::Angle => BaseType::Angle,
            Self::Date => BaseType::Date,
            Self::OwnType => return None,
        })
    }

    /// Whether a forms file of version 1 knows it (mitcad#5675).
    fn first_version(self) -> bool {
        matches!(self, Self::Text | Self::Number | Self::YesNo | Self::Choice)
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// A field of a form: the property it writes and how it is edited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropertyFormField {
    /// The property's set (`Purchasing`).
    pub set: String,
    /// The property's key (`Supplier`).
    pub key: String,
    /// What the form shows beside the field; the key when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub editor: FormEditor,
    /// The design's own type an `own_type` field writes (mitcad#5675).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub own_type: String,
    /// A choice field's values, in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The value shown when the owner has none: text, a number, true or
    /// false, or one of the choices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// The form cannot be applied while this field is blank.
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
}

impl PropertyFormField {
    /// The name the form shows the field by.
    pub fn label(&self) -> &str {
        if self.label.is_empty() {
            &self.key
        } else {
            &self.label
        }
    }
}

/// A named form of fields, in the order they are shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropertyForm {
    pub name: String,
    pub fields: Vec<PropertyFormField>,
}

/// A forms file: the forms of a design, to read into another one.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormsFile {
    format: String,
    version: u64,
    forms: Vec<PropertyForm>,
}

/// A number typed as text (a decimal comma too).
fn number_of(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// Yes or no typed as text.
fn yes_no_of(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" | "1" | "y" => Some(true),
        "no" | "false" | "0" | "n" => Some(false),
        _ => None,
    }
}

/// A field's default in the form its editor keeps it: text, a number,
/// true or false, a choice in the choice's spelling; none for a blank
/// text.
fn field_default(field: &PropertyFormField, label: &str) -> Result<Option<Value>, String> {
    let Some(default) = &field.default else {
        return Ok(None);
    };
    if default.is_null() {
        return Ok(None);
    }
    let wrong = |what: &str| format!("the default of {label} is not {what}");
    Ok(match field.editor {
        FormEditor::Text => match default {
            Value::String(text) if text.trim().is_empty() => None,
            Value::String(text) => Some(json!(text)),
            Value::Number(n) => Some(json!(n.to_string())),
            _ => return Err(wrong("text")),
        },
        FormEditor::Number => match default {
            Value::Number(n) => Some(json!(
                n.as_f64()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| wrong("a number"))?
            )),
            Value::String(text) if text.trim().is_empty() => None,
            Value::String(text) => Some(json!(number_of(text).ok_or_else(|| wrong("a number"))?)),
            _ => return Err(wrong("a number")),
        },
        FormEditor::YesNo => match default {
            Value::Bool(b) => Some(json!(b)),
            Value::String(text) => Some(json!(yes_no_of(text).ok_or_else(|| wrong("yes or no"))?)),
            _ => return Err(wrong("yes or no")),
        },
        FormEditor::Choice => match default {
            Value::String(text) if text.trim().is_empty() => None,
            Value::String(text) => Some(json!(
                field
                    .choices
                    .iter()
                    .find(|c| same_name(c, text))
                    .ok_or_else(|| wrong("one of its choices"))?
            )),
            _ => return Err(wrong("one of its choices")),
        },
        // The editors of mitcad#5675.
        FormEditor::Integer => match default {
            Value::Number(n) => Some(json!(n.as_i64().ok_or_else(|| wrong("a whole number"))?)),
            Value::String(text) if text.trim().is_empty() => None,
            Value::String(text) => Some(json!(
                text.trim()
                    .parse::<i64>()
                    .map_err(|_| wrong("a whole number"))?
            )),
            _ => return Err(wrong("a whole number")),
        },
        // A number in the type's unit, or a value as typed (`12 mm`,
        // `{param:Length}`), read when the form is applied.
        FormEditor::Length
        | FormEditor::Area
        | FormEditor::Volume
        | FormEditor::Mass
        | FormEditor::Angle => match default {
            Value::Number(n) => Some(json!(
                n.as_f64()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| wrong("a number"))?
            )),
            Value::String(text) if text.trim().is_empty() => None,
            Value::String(text) => Some(json!(text.trim())),
            _ => return Err(wrong("a number or a value with its unit")),
        },
        FormEditor::Date => match default {
            Value::String(text) if text.trim().is_empty() => None,
            Value::String(text) => {
                match PropertyValue::Text(text.trim().to_owned()).conform(BaseType::Date) {
                    Ok(PropertyValue::Text(date)) => Some(json!(date)),
                    _ => return Err(wrong("a date (YYYY-MM-DD)")),
                }
            }
            _ => return Err(wrong("a date (YYYY-MM-DD)")),
        },
        // Read as the type reads it when the form is applied.
        FormEditor::OwnType => match default {
            Value::String(text) if text.trim().is_empty() => None,
            Value::String(text) => Some(json!(text.trim())),
            Value::Number(_) | Value::Bool(_) => Some(default.clone()),
            _ => return Err(wrong("a value")),
        },
    })
}

impl PropertyForm {
    /// The form as the design keeps it (names trimmed, defaults in their
    /// editors' form), or why it cannot be kept.
    pub fn checked(self) -> Result<Self, String> {
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            return Err("a property form needs a name".to_owned());
        }
        if self.fields.is_empty() {
            return Err(format!("the form {name} has no fields"));
        }
        let mut fields: Vec<PropertyFormField> = Vec::with_capacity(self.fields.len());
        for field in self.fields {
            let set = field.set.trim().to_owned();
            let key = field.key.trim().to_owned();
            check_set_name(&set).map_err(|e| format!("{name}: {e}"))?;
            check_key(&key).map_err(|e| format!("{name}: {e}"))?;
            if crate::print_profile::print_set_of(&set).is_some() {
                return Err(format!(
                    "{name}: the print settings are set in their own fields, not in a form"
                ));
            }
            if fields
                .iter()
                .any(|f| same_name(&f.set, &set) && same_name(&f.key, &key))
            {
                return Err(format!("{name}: {set} / {key} is in the form twice"));
            }
            let label = field.label.trim().to_owned();
            let shown = if label.is_empty() {
                key.clone()
            } else {
                label.clone()
            };
            let mut choices: Vec<String> = Vec::with_capacity(field.choices.len());
            for choice in &field.choices {
                let choice = choice.trim();
                if choice.is_empty() {
                    return Err(format!("{name}: a choice of {shown} is empty"));
                }
                if choices.iter().any(|c| same_name(c, choice)) {
                    return Err(format!("{name}: {shown} lists the choice {choice} twice"));
                }
                choices.push(choice.to_owned());
            }
            match field.editor {
                FormEditor::Choice if choices.is_empty() => {
                    return Err(format!(
                        "{name}: the choice field {shown} needs its choices"
                    ));
                }
                FormEditor::Choice => {}
                _ if !choices.is_empty() => {
                    return Err(format!(
                        "{name}: only a choice field has choices, not {shown}"
                    ));
                }
                _ => {}
            }
            // An own type's field names its type; no other field does
            // (mitcad#5675).
            let own_type = field.own_type.trim().to_owned();
            match field.editor {
                FormEditor::OwnType if own_type.is_empty() => {
                    return Err(format!(
                        "{name}: the field {shown} needs the property type it writes"
                    ));
                }
                FormEditor::OwnType => {}
                _ if !own_type.is_empty() => {
                    return Err(format!(
                        "{name}: only a field of an own type names a type, not {shown}"
                    ));
                }
                _ => {}
            }
            let mut field = PropertyFormField {
                set,
                key,
                label,
                editor: field.editor,
                own_type,
                choices,
                default: field.default,
                required: field.required,
            };
            field.default = field_default(&field, &shown).map_err(|e| format!("{name}: {e}"))?;
            fields.push(field);
        }
        Ok(Self { name, fields })
    }
}

/// Why the design's forms cannot be kept together, if they cannot: each
/// valid, no name twice. The forms as kept.
pub(crate) fn checked_forms(forms: Vec<PropertyForm>) -> Result<Vec<PropertyForm>, String> {
    let mut kept: Vec<PropertyForm> = Vec::with_capacity(forms.len());
    for form in forms {
        let form = form.checked()?;
        if kept.iter().any(|f| same_name(&f.name, &form.name)) {
            return Err(format!("there are two forms named {}", form.name));
        }
        kept.push(form);
    }
    Ok(kept)
}

/// What applying a form does with one field.
#[derive(Debug, Clone)]
enum FieldChange {
    /// The owner shows this value already, or the field is blank and the
    /// owner stores none of its own.
    Keep,
    /// Sets the value as this type.
    Set { ty: String, value: Value },
    /// A blank field over the owner's own value: it goes.
    Remove,
}

/// A field that keeps the form from being applied, in words.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldProblem {
    /// The field's place in the form.
    pub field: usize,
    pub message: String,
}

/// What a type's values are, in words.
fn kind_in_words(base: BaseType) -> &'static str {
    match base {
        BaseType::Text => "text",
        BaseType::Integer => "a whole number",
        BaseType::Number => "a number",
        BaseType::Length => "a length",
        BaseType::Area => "an area",
        BaseType::Volume => "a volume",
        BaseType::Mass => "a mass",
        BaseType::Angle => "an angle",
        BaseType::Boolean => "yes or no",
        BaseType::Date => "a date (YYYY-MM-DD)",
    }
}

/// A value given for a field as text, for the messages.
fn input_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_owned(),
        other => other.to_string(),
    }
}

impl<K: Kernel> Document<K> {
    /// The design's property forms, in the order they were saved.
    pub fn property_forms(&self) -> &[PropertyForm] {
        &self.state.property_forms
    }

    /// A form by name (case-insensitive).
    pub fn property_form(&self, name: &str) -> Result<&PropertyForm, ModelError> {
        self.state
            .property_forms
            .iter()
            .find(|f| same_name(&f.name, name))
            .ok_or_else(|| invalid(format!("there is no property form {}", name.trim())))
    }

    /// Saves a form (the `save_property_form` command): a new one, or one
    /// of the same name replaced in its place. One undo step `Save
    /// Property Form <name>` that recomputes nothing; none when nothing
    /// changes. The form as kept.
    pub fn save_property_form(&mut self, form: PropertyForm) -> Result<PropertyForm, ModelError> {
        let form = form.checked().map_err(invalid)?;
        let at = self
            .state
            .property_forms
            .iter()
            .position(|f| same_name(&f.name, &form.name));
        if at.is_some_and(|i| self.state.property_forms[i] == form) {
            return Ok(form);
        }
        let label = format!("Save Property Form {}", form.name);
        let kept = form.clone();
        self.apply_with(move |state| {
            match at {
                Some(i) => state.property_forms[i] = form,
                None => state.property_forms.push(form),
            }
            Ok((label, (), false))
        })?;
        Ok(kept)
    }

    /// Removes a form (the `remove_property_form` command); the properties
    /// it filled in stay. One undo step.
    pub fn remove_property_form(&mut self, name: &str) -> Result<(), ModelError> {
        let name = self.property_form(name)?.name.clone();
        let label = format!("Remove Property Form {name}");
        self.apply_with(move |state| {
            state.property_forms.retain(|f| f.name != name);
            Ok((label, (), false))
        })
    }

    /// The text of a forms file with the design's forms, or those named
    /// (the `property_forms` query's `file`).
    pub fn property_forms_file(&self, names: Option<&[String]>) -> Result<String, ModelError> {
        let forms: Vec<PropertyForm> = match names {
            None => self.state.property_forms.clone(),
            Some(names) => names
                .iter()
                .map(|name| self.property_form(name).cloned())
                .collect::<Result<_, _>>()?,
        };
        // Version 2 only when a field needs it (mitcad#5675): a file of the
        // first editors stays readable by older MitCad versions.
        let version = if forms
            .iter()
            .flat_map(|f| &f.fields)
            .all(|f| f.editor.first_version())
        {
            FORMS_FILE_FIRST_VERSION
        } else {
            FORMS_FILE_VERSION
        };
        let file = FormsFile {
            format: FORMS_FILE_FORMAT.to_owned(),
            version,
            forms,
        };
        let mut text = serde_json::to_string_pretty(&file)
            .map_err(|e| invalid(format!("the forms cannot be written: {e}")))?;
        text.push('\n');
        Ok(text)
    }

    /// Reads a forms file's forms into the design (the
    /// `import_property_forms` command): each one new, or replacing the
    /// design's form of its name. Every form is checked first: one that
    /// cannot be kept refuses the file. One undo step `Import Property
    /// Forms`, none when every form is already the design's. The forms'
    /// names, in the file's order.
    pub fn import_property_forms(&mut self, text: &str) -> Result<Vec<String>, ModelError> {
        let file: FormsFile = serde_json::from_str(text)
            .map_err(|e| invalid(format!("this is not a property forms file: {e}")))?;
        if file.format != FORMS_FILE_FORMAT {
            return Err(invalid("this is not a property forms file"));
        }
        if file.version > FORMS_FILE_VERSION {
            return Err(invalid(
                "the property forms file is from a newer version of MitCad",
            ));
        }
        let forms = checked_forms(file.forms).map_err(invalid)?;
        let names: Vec<String> = forms.iter().map(|f| f.name.clone()).collect();
        let mut merged = self.state.property_forms.clone();
        for form in forms {
            match merged.iter().position(|f| same_name(&f.name, &form.name)) {
                Some(i) => merged[i] = form,
                None => merged.push(form),
            }
        }
        if merged == self.state.property_forms {
            return Ok(names);
        }
        self.apply_with(move |state| {
            state.property_forms = merged;
            Ok(("Import Property Forms".to_owned(), (), false))
        })?;
        Ok(names)
    }

    /// The property a field writes as the owner shows it now: its own, or
    /// for an occurrence its component's, or a library's.
    fn field_shown<'a>(
        shown: &'a [ShownProperty],
        field: &PropertyFormField,
    ) -> Option<&'a ShownProperty> {
        shown.iter().find(|s| {
            !s.read_only && same_name(&s.set, &field.set) && same_name(&s.property.key, &field.key)
        })
    }

    /// The type a field's value is set as: the shown property's when its
    /// editor fits it (an own type, a length for a number), else the
    /// editor's own: its standard type, or an own type's field its type
    /// (mitcad#5675).
    fn field_type(&self, field: &PropertyFormField, shown: Option<&ShownProperty>) -> String {
        let store = &self.state.properties;
        let existing = shown.and_then(|s| {
            store
                .base_of(&s.property.ty)
                .ok()
                .map(|base| (s.property.ty.clone(), base))
        });
        let Some(own) = field.editor.base() else {
            // An own type's field writes its type, in the type's spelling.
            return store
                .own_type(&field.own_type)
                .map_or_else(|| field.own_type.clone(), |t| t.name.clone());
        };
        let fits = |base: BaseType| match field.editor {
            FormEditor::Number => base.is_numeric(),
            // Text, a choice, yes/no and the types of mitcad#5675: a
            // property of the same base (an own type based on it too).
            _ => base == own,
        };
        match existing {
            Some((ty, base)) if fits(base) => ty,
            _ => own.as_str().to_owned(),
        }
    }

    /// What applying `values` (one per field, in the form's order; null or
    /// blank text for an empty field) to `owner` does with each field, or
    /// every field's problem.
    fn plan_property_form(
        &self,
        form: &PropertyForm,
        owner: PropertyOwner,
        values: &[Value],
    ) -> Result<Vec<FieldChange>, Vec<FieldProblem>> {
        if values.len() != form.fields.len() {
            return Err(vec![FieldProblem {
                field: 0,
                message: format!(
                    "the form {} has {} fields, not {}",
                    form.name,
                    form.fields.len(),
                    values.len()
                ),
            }]);
        }
        let shown = self.shown_properties(owner, false);
        let store = &self.state.properties;
        let mut changes = Vec::with_capacity(values.len());
        let mut problems = Vec::new();
        for (i, (field, value)) in form.fields.iter().zip(values).enumerate() {
            let label = field.label();
            let current = Self::field_shown(&shown, field);
            let blank = match value {
                Value::Null => true,
                Value::String(text) => text.trim().is_empty(),
                _ => false,
            };
            if blank {
                if field.required {
                    problems.push(FieldProblem {
                        field: i,
                        message: format!("{label} needs a value"),
                    });
                } else if store.get(owner, &field.set, &field.key).is_some() {
                    changes.push(FieldChange::Remove);
                } else {
                    changes.push(FieldChange::Keep);
                }
                continue;
            }
            let input = match (field.editor, value) {
                (FormEditor::Choice, _) => {
                    let text = input_text(value);
                    match field.choices.iter().find(|c| same_name(c, &text)) {
                        Some(choice) => json!(choice),
                        None => {
                            problems.push(FieldProblem {
                                field: i,
                                message: format!(
                                    "{label} is one of {}, not “{text}”",
                                    field.choices.join(", ")
                                ),
                            });
                            continue;
                        }
                    }
                }
                (FormEditor::Text, Value::String(text)) => json!(text.trim()),
                (FormEditor::Text, other) => json!(input_text(other)),
                (FormEditor::YesNo, Value::Bool(b)) => json!(b),
                (FormEditor::YesNo, other) => match yes_no_of(&input_text(other)) {
                    Some(b) => json!(b),
                    None => {
                        problems.push(FieldProblem {
                            field: i,
                            message: format!("{label} is yes or no, not “{}”", input_text(other)),
                        });
                        continue;
                    }
                },
                // An own type's value as given (mitcad#5675), read as the
                // type reads it.
                (FormEditor::OwnType, Value::String(text)) => json!(text.trim()),
                (FormEditor::OwnType, other) => other.clone(),
                // A number as text: read in the property's unit, or with
                // its own (`12 mm`); a number or quantity also as one
                // parameter reference (`{param:Length}`, mitcad#5434); a
                // whole number and a date as text too (mitcad#5675).
                (
                    FormEditor::Number
                    | FormEditor::Integer
                    | FormEditor::Length
                    | FormEditor::Area
                    | FormEditor::Volume
                    | FormEditor::Mass
                    | FormEditor::Angle
                    | FormEditor::Date,
                    other,
                ) => json!(input_text(other)),
            };
            let ty = self.field_type(field, current);
            let value = match self.property_value_of(&ty, &input, None) {
                Ok(value) => value,
                Err(error) => {
                    let own = store.own_type(&ty).filter(|t| !t.values.is_empty());
                    // A parameter that does not fit says why
                    // (mitcad#5675: `the parameter is a length, not an
                    // area`).
                    let reference = input.as_str().and_then(parameter_reference).is_some();
                    let message = match (own, store.base_of(&ty)) {
                        (None, Ok(base)) if !reference => format!(
                            "{label} needs {}, not “{}”",
                            kind_in_words(base),
                            input_text(&input)
                        ),
                        _ => format!("{label}: {error}"),
                    };
                    problems.push(FieldProblem { field: i, message });
                    continue;
                }
            };
            let unchanged = current
                .is_some_and(|c| same_name(&c.property.ty, &ty) && c.property.value.same(&value));
            changes.push(if unchanged {
                FieldChange::Keep
            } else {
                FieldChange::Set { ty, value: input }
            });
        }
        if problems.is_empty() {
            Ok(changes)
        } else {
            Err(problems)
        }
    }

    /// The problems that keep `values` from being applied to `owner` with
    /// the form (none when it can be applied).
    pub fn property_form_problems(
        &self,
        name: &str,
        owner: PropertyOwner,
        values: &[Value],
    ) -> Result<Vec<FieldProblem>, ModelError> {
        let form = self.property_form(name)?;
        Ok(self
            .plan_property_form(form, owner, values)
            .err()
            .unwrap_or_default())
    }

    /// Applies a form to an owner (the `apply_property_form` command):
    /// `values` one per field, in the form's order (null or blank text for
    /// an empty field). Every field is checked first: a blank required
    /// field or a value that does not fit refuses the whole form, naming
    /// the fields. Then each value that differs from the one the owner
    /// shows is set as an ordinary typed property (its type the existing
    /// property's when the editor fits it), and a blank field removes the
    /// owner's own value; all as one undo step `Apply <form>`, none when
    /// nothing changes. How many properties changed.
    pub fn apply_property_form(
        &mut self,
        name: &str,
        owner: PropertyOwner,
        values: &[Value],
    ) -> Result<usize, ModelError> {
        let form = self.property_form(name)?.clone();
        self.check_property_owner(owner)?;
        let changes = self
            .plan_property_form(&form, owner, values)
            .map_err(|problems| {
                invalid(
                    problems
                        .iter()
                        .map(|p| p.message.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                )
            })?;
        let count = changes
            .iter()
            .filter(|c| !matches!(c, FieldChange::Keep))
            .count();
        if count == 0 {
            return Ok(0);
        }
        let depth = self.undo_depth();
        self.as_one_step(|doc| {
            for (field, change) in form.fields.iter().zip(&changes) {
                let result = match change {
                    FieldChange::Keep => Ok(()),
                    FieldChange::Set { ty, value } => doc
                        .set_property(
                            owner,
                            &field.set,
                            &field.key,
                            Some(ty),
                            Some(value),
                            None,
                            Source::User,
                            None,
                        )
                        .map(|_| ()),
                    FieldChange::Remove => doc.remove_property(owner, &field.set, &field.key),
                };
                result.map_err(|e| invalid(format!("{}: {e}", field.label())))?;
            }
            Ok(())
        })?;
        self.merge_undo(depth, &format!("Apply {}", form.name));
        Ok(count)
    }

    /// A form's fields filled in for an owner (the `property_form` query):
    /// each field's definition with `value` (the owner's value as shown,
    /// for yes/no true or false; else the default; else null) and `from`
    /// (`value`: the owner's own, `inherited`: its component's or a
    /// library's, `default`, `empty`). With `values`, also the `problems`
    /// that keep them from being applied: `field` (its place), `label`,
    /// `message`.
    pub fn property_form_json(
        &self,
        name: &str,
        owner: PropertyOwner,
        values: Option<&[Value]>,
    ) -> Result<Value, ModelError> {
        let form = self.property_form(name)?;
        let shown = self.shown_properties(owner, false);
        let mut fields = Vec::with_capacity(form.fields.len());
        for (i, field) in form.fields.iter().enumerate() {
            let current = Self::field_shown(&shown, field);
            let (value, from) = match current {
                Some(current) => {
                    let shown = self.property_json(current);
                    let text = shown["text"].as_str().unwrap_or_default().to_owned();
                    // What the field edits (mitcad#5675): a value that
                    // refers to others as written, a number shown rounded
                    // as its value, so that applying the form unchanged
                    // keeps it.
                    let editable = shown
                        .get("written")
                        .or_else(|| shown.get("edit_text"))
                        .and_then(Value::as_str)
                        .map_or_else(|| text.clone(), str::to_owned);
                    let value = match (field.editor, &current.property.value) {
                        (FormEditor::YesNo, PropertyValue::Boolean(b)) => json!(b),
                        (FormEditor::YesNo, _) => {
                            yes_no_of(&text).map_or(Value::Null, |b| json!(b))
                        }
                        (FormEditor::Choice, _) => json!(
                            field
                                .choices
                                .iter()
                                .find(|c| same_name(c, &text))
                                .cloned()
                                .unwrap_or(text)
                        ),
                        // A plain number without its label, so that it
                        // reads back as it is; a quantity with its unit.
                        (FormEditor::Number, PropertyValue::Integer(i)) => json!(i.to_string()),
                        (FormEditor::Number, PropertyValue::Number(n))
                            if !self
                                .state
                                .properties
                                .base_of(&current.property.ty)
                                .is_ok_and(BaseType::is_quantity) =>
                        {
                            json!(crate::expr::format_number(*n, 6))
                        }
                        (FormEditor::Integer, PropertyValue::Integer(i)) => json!(i.to_string()),
                        // An own yes/no type's field as true or false.
                        (FormEditor::OwnType, PropertyValue::Boolean(b)) => json!(b),
                        _ => json!(editable),
                    };
                    let from = if current.inherited || current.property.source == Source::Library {
                        "inherited"
                    } else {
                        "value"
                    };
                    (value, from)
                }
                None => match &field.default {
                    Some(Value::Number(n)) => (
                        json!(n.as_f64().map(|n| n.to_string()).unwrap_or_default()),
                        "default",
                    ),
                    Some(default) => (default.clone(), "default"),
                    None => (Value::Null, "empty"),
                },
            };
            let mut entry = serde_json::to_value(field).unwrap_or_default();
            entry["index"] = json!(i);
            entry["label"] = json!(field.label());
            entry["required"] = json!(field.required);
            entry["value"] = value;
            entry["from"] = json!(from);
            if let Some(current) = current {
                entry["type"] = json!(current.property.ty);
            }
            // An own type's field (mitcad#5675): its type's base, and the
            // values it allows as text, to choose from.
            if field.editor == FormEditor::OwnType
                && let Some(own) = self.state.properties.own_type(&field.own_type)
            {
                entry["base"] = json!(own.base.as_str());
                if !own.values.is_empty() {
                    let unit = self.property_unit(&own.name);
                    let texts: Vec<String> = own
                        .values
                        .iter()
                        .map(|v| format_value(own.base, v, unit, own.unit.as_deref()))
                        .collect();
                    entry["values"] = json!(texts);
                }
            }
            fields.push(entry);
        }
        let mut answer = json!({
            "name": form.name,
            "owner": owner.to_string(),
            "fields": fields,
        });
        if let Some(values) = values {
            let problems: Vec<Value> = self
                .property_form_problems(name, owner, values)?
                .iter()
                .map(|p| {
                    json!({
                        "field": p.field,
                        "label": form.fields.get(p.field).map(|f| f.label()).unwrap_or_default(),
                        "message": p.message,
                    })
                })
                .collect();
            answer["problems"] = json!(problems);
        }
        Ok(answer)
    }
}
