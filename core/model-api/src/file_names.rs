// SPDX-License-Identifier: MIT
//! The design's file name (mitcad#6006; `reference/parameters.md`, "A
//! design's file name as a computed value"): the application's command
//! `set_file_name`, which gives the document the name its file has now, the
//! root's computed `File name`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum FileNameCommand {
        "set_file_name" => Set {
            /// The file's name without its folder and `.mitcad` (the
            /// caller leaves them out), kept as given, or the window's name
            /// of a design never saved; null, empty, spaces only or left
            /// out: none.
            #[serde(default)]
            name: Option<String>,
        },
    }
}

/// Runs `set_file_name`: answers with the name the design has now
/// (`file_name`, null for none). No undo step, nothing saved.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: FileNameCommand,
) -> Result<Value, ApiError> {
    let FileNameCommand::Set { name } = command;
    doc.set_file_name(name.as_deref());
    Ok(json!({"file_name": doc.file_name()}))
}
