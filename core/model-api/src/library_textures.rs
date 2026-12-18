// SPDX-License-Identifier: MIT
//! Texture sets fetched for library appearances (mitcad#4092, see
//! `reference/linked-designs.md`, "Library textures"): the command `embed_library_texture`,
//! run by `Document::embed_library_texture`. The `appearances` query lists
//! each library look's set as `online_texture`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::appearance::Texture;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum LibraryTextureCommand {
        "embed_library_texture" => Embed {
            /// The library appearance's id.
            appearance: String,
            /// The set, every image embedded; null (or left out) takes the
            /// embedded one away.
            #[serde(default)]
            texture: Option<Texture>,
        },
    }
}

/// Runs the command; the answer says whether the design changed.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: LibraryTextureCommand,
) -> Result<Value, ApiError> {
    let LibraryTextureCommand::Embed {
        appearance,
        texture,
    } = command;
    let changed = doc.embed_library_texture(&appearance, texture)?;
    Ok(json!({"changed": changed}))
}
