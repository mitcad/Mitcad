// SPDX-License-Identifier: MIT
//! Clone Body (mitcad#3834, see `reference/solid-features.md`, "clone_body"): the command
//! `clone_body`, run by `Document::clone_body`, and the query
//! `body_timeline`, by `Document::body_timeline`.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum CloneBodyCommand {
        "clone_body" => Clone {
            /// The body to clone, at the timeline marker.
            body: BodyUid,
        },
    }
}

/// The `body_timeline` query: the steps of one body's history.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BodyTimelineQuery {
    body: BodyUid,
}

/// Runs the command; the answer names what it made.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: CloneBodyCommand,
) -> Result<Value, ApiError> {
    let CloneBodyCommand::Clone { body } = command;
    let made = doc.clone_body(body)?;
    Ok(json!({
        "feature": made.copy.uid,
        "body": made.body,
        "body_name": doc.body_name(made.body),
        "component_feature": made.component_feature.uid,
        "component": made.component,
        "name": doc.assembly().name(made.component),
        "occurrence": made.occurrence,
    }))
}

/// The query's answer: the steps in timeline order and the component the
/// body ends in.
pub(crate) fn timeline<K: Kernel>(
    doc: &Document<K>,
    query: &BodyTimelineQuery,
) -> Result<Value, ApiError> {
    let found = doc.body_timeline(query.body)?;
    Ok(json!({
        "body": query.body,
        "name": doc.body_name(query.body),
        "component": found.component,
        "features": found.features,
    }))
}
