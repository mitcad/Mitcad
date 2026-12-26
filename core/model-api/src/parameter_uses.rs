// SPDX-License-Identifier: MIT
//! The `parameter_uses` query (mitcad#3112, GitHub mitcad/Mitcad#955):
//! Where Used of one parameter, read-only, or the parameters a field's
//! value refers to, for Where Used to choose from.

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ParameterUsesQuery {
    /// The parameter whose uses are listed.
    #[serde(default)]
    name: Option<String>,
    /// Without `name`: a field's value, whose parameters are listed
    /// (`parameters`) for Where Used to choose from.
    #[serde(default)]
    expression: Option<String>,
    /// With `expression`: the field's own parameter, listed after the
    /// value's when the design has it.
    #[serde(default)]
    own: Option<String>,
}

/// The answer: the parameter with its `uses` for a `name`, else
/// `{"parameters": [...]}` for the `expression` and `own` (none for
/// neither).
pub(super) fn parameter_uses_json<K: Kernel>(
    doc: &Document<K>,
    query: &ParameterUsesQuery,
) -> Result<Value, ApiError> {
    let state = doc.state();
    // Without a name: the parameters of the value, none for no value.
    let Some(name) = query.name.as_deref().map(str::trim) else {
        let mut names = query
            .expression
            .as_deref()
            .map(|text| state.expression_parameter_names(text))
            .unwrap_or_default();
        if let Some(own) = query.own.as_deref().map(str::trim)
            && !own.is_empty()
            && state.parameters.find(own).is_some()
            && !names.iter().any(|n| n == own)
        {
            names.push(own.to_owned());
        }
        return Ok(json!({ "parameters": names }));
    };
    let Some(uses) = state.parameter_uses(name) else {
        return Err(ApiError(format!("unknown parameter {name}")));
    };
    let parameter = state
        .parameters
        .find(name)
        .and_then(|id| state.parameters.get(id));
    let uses: Vec<Value> = uses
        .iter()
        .map(|u| {
            let mut value = json!({
                "kind": u.kind.as_str(),
                "direct": u.direct(),
                "via": u.via,
            });
            let fields = [
                ("owner", u.owner.as_ref()),
                ("owner_type", u.owner_type.as_ref()),
                ("component", u.component.as_ref()),
                ("field", u.field.as_ref()),
                ("slot", u.slot.as_ref()),
                ("parameter", u.parameter.as_ref()),
                ("expression", u.expression.as_ref()),
                ("text", u.text.as_ref()),
            ];
            for (key, field) in fields {
                if let Some(field) = field {
                    value[key] = json!(field);
                }
            }
            if u.own {
                value["own"] = json!(true);
            }
            if u.suppressed {
                value["suppressed"] = json!(true);
            }
            value
        })
        .collect();
    Ok(json!({
        "name": name,
        "kind": parameter.map(|p| p.kind().as_str()),
        "expression": parameter.map(|p| p.expression()),
        "uses": uses,
    }))
}
