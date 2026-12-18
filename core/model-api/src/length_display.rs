// SPDX-License-Identifier: MIT
//! How the design shows lengths (mitcad#3252,
//! `mitcad_model::Document::set_length_display`; see `reference/core.md`,
//! "Fractional inch display"): the `set_length_display` command. The
//! `document` query's `units` has the display as `length_display`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, LengthDisplay};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum LengthDisplayCommand {
        // `decimal`, `fractional_inches` or `feet_inches`.
        "set_length_display" => Set {
            display: String,
        },
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: LengthDisplayCommand,
) -> Result<Value, ApiError> {
    match command {
        LengthDisplayCommand::Set { display } => {
            let Some(chosen) = LengthDisplay::from_name(&display) else {
                let names: Vec<&str> = LengthDisplay::ALL.iter().map(|d| d.name()).collect();
                return Err(ApiError(format!(
                    "“{display}” is not a display of lengths: one of {}",
                    names.join(", ")
                )));
            };
            doc.set_length_display(chosen)
                .map_err(|e| ApiError(e.to_string()))?;
            Ok(json!({"display": doc.length_display().name()}))
        }
    }
}
