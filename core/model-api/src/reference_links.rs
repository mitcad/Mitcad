// SPDX-License-Identifier: MIT
//! A Reference Faces' or Reference Edges' link to its sources (mitcad#3200,
//! see `reference/sketch-projections.md`, "Reference Faces and Reference Edges"): the commands
//! `detach_reference` and `link_reference`, run by
//! `Document::detach_reference` and `Document::link_reference`.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::internal::document::status_text;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum ReferenceLinkCommand {
        "detach_reference" => Detach {
            /// The `reference_faces` or `reference_edges` feature.
            feature: FeatureUid,
        },
        "link_reference" => Link {
            /// The detached `reference_faces` or `reference_edges` feature.
            feature: FeatureUid,
        },
    }
}

/// Runs the command; the answer has the feature, whether it is now
/// `linked`, and its `status` after the change.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: ReferenceLinkCommand,
) -> Result<Value, ApiError> {
    let (feature, linked) = match command {
        ReferenceLinkCommand::Detach { feature } => {
            doc.detach_reference(feature)?;
            (feature, false)
        }
        ReferenceLinkCommand::Link { feature } => {
            doc.link_reference(feature)?;
            (feature, true)
        }
    };
    let status = doc.status(feature);
    let warnings = doc.warnings(feature);
    Ok(json!({
        "feature": feature.to_string(),
        "linked": linked,
        "status": status_text(status, warnings),
    }))
}
