// SPDX-License-Identifier: MIT
//! Property forms in commands and queries (mitcad#3247,
//! `mitcad_model::Document::save_property_form` and the rest; see
//! `reference/parameters.md`, "Property forms"): `save_property_form`,
//! `remove_property_form`, `apply_property_form`, `import_property_forms`,
//! and the `property_forms` and `property_form` queries.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::properties::PropertiesCrateOps;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, PropertyForm, PropertyFormField};

named_enum! {
    /// The variants are the commands' names (`save_property_form`, ...).
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum PropertyFormCommand {
        // A new form, or the form of that name replaced.
        "save_property_form" => Save {
            name: String,
            fields: Vec<PropertyFormField>,
        },
        "remove_property_form" => Remove {
            name: String,
        },
        // One value per field, in the form's order (null or "" for an
        // empty field).
        "apply_property_form" => Apply {
            name: String,
            owner: String,
            values: Vec<Value>,
        },
        // A forms file's text, as the `property_forms` query's `file`.
        "import_property_forms" => Import {
            text: String,
        },
    }
}

/// The `property_forms` query: the design's forms, or those named.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PropertyFormsQuery {
    #[serde(default)]
    names: Option<Vec<String>>,
}

/// The `property_form` query: a form filled in for an owner, and with
/// `values` what keeps them from being applied.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PropertyFormQuery {
    name: String,
    owner: String,
    #[serde(default)]
    values: Option<Vec<Value>>,
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: PropertyFormCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        PropertyFormCommand::Save { name, fields } => {
            let form = doc.save_property_form(PropertyForm { name, fields })?;
            json!({"name": form.name, "fields": form.fields.len()})
        }
        PropertyFormCommand::Remove { name } => {
            doc.remove_property_form(&name)?;
            json!({})
        }
        PropertyFormCommand::Apply {
            name,
            owner,
            values,
        } => {
            let owner = doc.property_owner_ref(&owner)?;
            let changed = doc.apply_property_form(&name, owner, &values)?;
            json!({"owner": owner.to_string(), "changed": changed})
        }
        PropertyFormCommand::Import { text } => {
            json!({"names": doc.import_property_forms(&text)?})
        }
    })
}

/// The `property_forms` query: `forms` (`name`, `fields` as saved) and
/// `file`, the text of a forms file with them.
pub(crate) fn property_forms_json<K: Kernel>(
    doc: &Document<K>,
    query: &PropertyFormsQuery,
) -> Result<Value, ApiError> {
    let file = doc.property_forms_file(query.names.as_deref())?;
    let forms: Vec<&PropertyForm> = match &query.names {
        None => doc.property_forms().iter().collect(),
        Some(names) => names
            .iter()
            .map(|name| doc.property_form(name))
            .collect::<Result<_, _>>()?,
    };
    Ok(json!({"forms": forms, "file": file}))
}

/// The `property_form` query.
pub(crate) fn property_form_json<K: Kernel>(
    doc: &Document<K>,
    query: &PropertyFormQuery,
) -> Result<Value, ApiError> {
    let owner = doc.property_owner_ref(&query.owner)?;
    Ok(doc.property_form_json(&query.name, owner, query.values.as_deref())?)
}
