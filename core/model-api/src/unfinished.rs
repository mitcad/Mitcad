// SPDX-License-Identifier: MIT
//! The unfinished features at the API's door (mitcad#7998): while a program
//! hides them (`mitcad_model::unfinished`), their commands and queries, their
//! kinds of studies and a design's own studies of those kinds are refused in
//! words, whoever asks. The design keeps what it has of them: such a study is
//! listed as one that cannot be opened, and can be deleted.

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::{SimulationStudy, StudyKind};
use mitcad_model::unfinished;
use serde_json::{Value, json};

use super::ApiError;

/// The refusal of a command, a query or a field of a hidden feature.
pub fn not_available(name: &str) -> String {
    format!("{name} is not available in this version of MitCad")
}

/// Why a command or a query of this name is refused, while its feature is
/// hidden.
pub fn refused_name(name: &str) -> Option<String> {
    (unfinished::api_command_hidden(name) || unfinished::api_query_hidden(name))
        .then(|| not_available(name))
}

/// A study's kind as the API writes it.
fn kind_name(kind: StudyKind) -> String {
    match serde_json::to_value(kind) {
        Ok(Value::String(name)) => name,
        _ => String::new(),
    }
}

/// Whether this program cannot open the study.
pub(super) fn closed_study(study: &SimulationStudy) -> bool {
    unfinished::hidden().next().is_some() && unfinished::study_kind_hidden(&kind_name(study.kind))
}

/// Why a closed study is refused.
fn closed(study: &str) -> String {
    format!(
        "{study} cannot be opened in this version of MitCad; it stays in the design as it is, and can only be deleted"
    )
}

/// The row of a closed study in `simulation_studies`.
pub(super) fn closed_row(study: &SimulationStudy) -> Value {
    json!({
        "name": study.name,
        "identity": study.identity.id().number(),
        "available": false,
        "why": closed(&study.name),
    })
}

fn refuse_study<K: Kernel>(doc: &Document<K>, name: &Value) -> Result<(), ApiError> {
    match name.as_str().map(|name| doc.simulation_study(name)) {
        Some(Ok(study)) if closed_study(study) => Err(ApiError(closed(&study.name))),
        _ => Ok(()),
    }
}

/// Refuses a command of a hidden feature, one that would make its kind of
/// study, and one on such a study, but its deletion.
pub(super) fn refuse_command<K: Kernel>(
    doc: &Document<K>,
    command: &Value,
) -> Result<(), ApiError> {
    if unfinished::hidden().next().is_none() {
        return Ok(());
    }
    let name = command["cmd"].as_str().unwrap_or_default();
    if let Some(why) = refused_name(name) {
        return Err(ApiError(why));
    }
    if !name.contains("simulation") {
        return Ok(());
    }
    if let Some(kind) = command["kind"].as_str()
        && unfinished::study_kind_hidden(kind)
    {
        return Err(ApiError(not_available(kind)));
    }
    if let Some(field) = unfinished::hidden()
        .flat_map(|feature| feature.api_fields)
        .find(|field| command.get(**field).is_some())
    {
        return Err(ApiError(not_available(field)));
    }
    if matches!(name, "add_simulation_study" | "delete_simulation_study") {
        return Ok(());
    }
    refuse_study(doc, &command["name"])
}

/// Refuses a query of a hidden feature and one about a study of its kind.
pub(super) fn refuse_query<K: Kernel>(doc: &Document<K>, query: &Value) -> Result<(), ApiError> {
    if unfinished::hidden().next().is_none() {
        return Ok(());
    }
    let name = query["query"].as_str().unwrap_or_default();
    if let Some(why) = refused_name(name) {
        return Err(ApiError(why));
    }
    if name.contains("simulation") {
        refuse_study(doc, &query["study"])?;
    }
    Ok(())
}

/// A refusal without the hidden features' names, where it lists what is
/// known ("unknown variant `x`, expected one of `a`, `b`").
pub(super) fn without_hidden_names(error: ApiError) -> ApiError {
    let mut text = error.0;
    if text.contains("expected") {
        for feature in unfinished::hidden() {
            for name in [
                feature.study_kinds,
                feature.api_commands,
                feature.api_queries,
                feature.api_fields,
            ]
            .into_iter()
            .flatten()
            {
                text = text
                    .replace(&format!(", `{name}`"), "")
                    .replace(&format!("`{name}`, "), "");
            }
        }
    }
    ApiError(text)
}
