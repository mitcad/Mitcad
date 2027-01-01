// SPDX-License-Identifier: MIT
//! Copy and Paste of bodies between designs (mitcad#4094, see
//! `reference/solid-features.md`, "copy_bodies" and "paste_bodies"): the query
//! `copy_bodies`, answered by `Document::copy_bodies`, and the command
//! `paste_bodies`, run by `Document::paste_bodies`. Of components with their
//! history (mitcad#8101): `copy_components` and `paste_components`, by
//! `Document::copy_components` and `Document::paste_components`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{CopiedBodies, CopiedBody, CopiedComponents};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum BodyPasteCommand {
        "paste_bodies" => Paste {
            /// The bodies as `copy_bodies` gave them.
            bodies: Vec<CopiedBody>,
            /// The design they were copied from (`copy_bodies`' `source`),
            /// a label only.
            #[serde(default)]
            source: String,
        },
        /// Paste New of components copied from another design (mitcad#8101).
        "paste_components" => PasteComponents {
            /// The copy as `copy_components` gave it.
            copied: CopiedComponents,
        },
    }
}

/// A body to copy where it is shown.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShownBody {
    body: BodyUid,
    /// The occurrence path it is shown through (uids `O1/O4` or names);
    /// empty or left out: a body of the root.
    #[serde(default)]
    occurrence: String,
}

/// The `copy_bodies` query: bodies and occurrences to copy.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CopyBodiesQuery {
    #[serde(default)]
    bodies: Vec<ShownBody>,
    /// Occurrence paths from the root: their visible bodies.
    #[serde(default)]
    occurrences: Vec<String>,
}

/// The occurrence path a query names; the empty text is the root.
fn path_of<K: Kernel>(doc: &Document<K>, text: &str) -> Result<Vec<OccurrenceUid>, ApiError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    doc.assembly()
        .find_path(text)
        .ok_or_else(|| ApiError(format!("no occurrence path {text}")))
}

/// The query's answer: the copy, to keep on a clipboard and give
/// `paste_bodies`, with the bodies' names.
pub(crate) fn copy<K: Kernel>(
    doc: &Document<K>,
    query: &CopyBodiesQuery,
) -> Result<Value, ApiError> {
    let bodies = query
        .bodies
        .iter()
        .map(|b| Ok((b.body, path_of(doc, &b.occurrence)?)))
        .collect::<Result<Vec<_>, ApiError>>()?;
    let occurrences = query
        .occurrences
        .iter()
        .map(|o| path_of(doc, o))
        .collect::<Result<Vec<_>, ApiError>>()?;
    let copied: CopiedBodies = doc.copy_bodies(&bodies, &occurrences)?;
    let names: Vec<&str> = copied.bodies.iter().map(|b| b.name.as_str()).collect();
    Ok(json!({
        "source": copied.source,
        "count": copied.bodies.len(),
        "names": names,
        "bodies": copied.bodies,
    }))
}

/// The `copy_components` query (mitcad#8101): occurrences to copy with
/// their components and history.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CopyComponentsQuery {
    /// Occurrence paths from the root (uids `O1/O4` or names).
    occurrences: Vec<String>,
}

/// The query's answer: the copy, to keep on a clipboard and give
/// `paste_components`.
pub(crate) fn copy_components<K: Kernel>(
    doc: &Document<K>,
    query: &CopyComponentsQuery,
) -> Result<Value, ApiError> {
    let occurrences = query
        .occurrences
        .iter()
        .map(|o| path_of(doc, o))
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(json!(doc.copy_components(&occurrences)?))
}

/// Runs the command; the answer names what it made.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: BodyPasteCommand,
) -> Result<Value, ApiError> {
    match command {
        BodyPasteCommand::Paste { bodies, source } => {
            let pasted = doc.paste_bodies(&CopiedBodies { source, bodies })?;
            let names: Vec<String> = pasted.bodies.iter().map(|b| doc.body_name(*b)).collect();
            Ok(json!({
                "feature": pasted.feature,
                "feature_name": pasted.name,
                "bodies": pasted.bodies,
                "names": names,
                "component": doc.assembly().active,
            }))
        }
        BodyPasteCommand::PasteComponents { copied } => {
            let pasted = doc.paste_components(&copied)?;
            let a = doc.assembly();
            let made: Vec<Value> = pasted
                .occurrences
                .iter()
                .map(|(component, occurrence)| {
                    json!({
                        "component": component,
                        "occurrence": occurrence,
                        "name": a.occurrence_name(*occurrence),
                    })
                })
                .collect();
            Ok(json!({"components": made, "component": a.active}))
        }
    }
}
