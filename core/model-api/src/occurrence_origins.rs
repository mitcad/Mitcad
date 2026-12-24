// SPDX-License-Identifier: MIT
//! The eye of an occurrence's Origin folder (mitcad#6001,
//! `reference/assemblies.md` "An occurrence's origin drawn by its eye"): the
//! command `set_occurrence_origin_visible`, run by
//! `Document::set_occurrence_origin_visible`; the `document` query gives
//! the eyes that are on as `display.occurrence_origins`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum OccurrenceOriginCommand {
        "set_occurrence_origin_visible" => Set {
            /// The occurrence: its path from the root by uids or names
            /// (`O1/O4`, `Arm:1/Pin:2`), or its uid or name while it is
            /// placed in one place only.
            occurrence: String,
            /// The component's origin drawn there or not.
            visible: bool,
        },
    }
}

/// Runs a `set_occurrence_origin_visible` command: `{}`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: OccurrenceOriginCommand,
) -> Result<Value, ApiError> {
    let OccurrenceOriginCommand::Set {
        occurrence,
        visible,
    } = command;
    doc.set_occurrence_origin_visible(&occurrence, visible)?;
    Ok(json!({}))
}
