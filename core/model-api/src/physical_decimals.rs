// SPDX-License-Identifier: MIT
//! The design's decimals of masses, areas and volumes (mitcad#3189,
//! `mitcad_model::Document::set_physical_decimals`; see `commands.md`,
//! "Decimals of physical properties"): the `set_physical_decimals` command
//! and the `physical_decimals` query. Physical Properties (the `properties`
//! answer's `decimals`) and the drawings' title blocks
//! (`drawing_templates.rs`) show these quantities with them.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum PhysicalDecimalsCommand {
        // 0 to 6 decimals, or null (left out) for the automatic texts.
        "set_physical_decimals" => Set {
            decimals: Option<u8>,
        },
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: PhysicalDecimalsCommand,
) -> Result<Value, ApiError> {
    match command {
        PhysicalDecimalsCommand::Set { decimals } => {
            doc.set_physical_decimals(decimals)
                .map_err(|e| ApiError(e.to_string()))?;
            Ok(physical_decimals_json(doc))
        }
    }
}

/// The `physical_decimals` query: `{"decimals"}`, a number of decimals or
/// null for the automatic texts.
pub(crate) fn physical_decimals_json<K: Kernel>(doc: &Document<K>) -> Value {
    json!({"decimals": doc.physical_decimals()})
}
