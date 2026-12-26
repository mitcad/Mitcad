// SPDX-License-Identifier: MIT
//! Copy and paste of a planar sketch as a sketch of its own (mitcad#2904,
//! see `reference/sketch-geometry.md`, "Paste a sketch as a new sketch"): the command
//! `paste_sketch`, run by `Document::paste_sketch`.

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
    pub(crate) enum SketchPasteCommand {
        "paste_sketch" => Paste {
            /// The planar sketch copied (its uid).
            sketch: FeatureUid,
        },
    }
}

/// Runs the command; the answer has the copy's `uid`, `name`, the
/// `parameters` made for it, its `status` after the paste, and its
/// `warnings` when a reference it took from the source warns at the
/// marker. A failure is the answer's `error` (with `failed_features`),
/// which every command's answer has (null when nothing failed).
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SketchPasteCommand,
) -> Result<Value, ApiError> {
    match command {
        SketchPasteCommand::Paste { sketch } => {
            let added = doc.paste_sketch(sketch)?;
            let status = doc.status(added.uid);
            let warnings = doc.warnings(added.uid);
            let mut reply = json!({
                "uid": added.uid.to_string(),
                "name": added.name,
                "parameters": added.parameters,
                "status": status_text(status, warnings),
            });
            if !warnings.is_empty() {
                reply["warnings"] = json!(warnings);
            }
            Ok(reply)
        }
    }
}
