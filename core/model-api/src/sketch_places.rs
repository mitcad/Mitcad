// SPDX-License-Identifier: MIT
//! Where a sketch of a component placed several times was made
//! (mitcad#4478, `reference/sketch-geometry.md` "Where a sketch of a component placed
//! several times was made"): the command `set_sketch_place`, run by
//! `Document::set_sketch_place`; the timeline gives the kept place as a
//! sketch's `place`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum SketchPlaceCommand {
        "set_sketch_place" => Set {
            /// The sketch (either kind).
            sketch: FeatureUid,
            /// The occurrence path it was made on (`O2`, `O1/O4`); empty or
            /// left out: none kept.
            #[serde(default)]
            occurrence: String,
        },
    }
}

/// Runs a `set_sketch_place` command: `{}`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SketchPlaceCommand,
) -> Result<Value, ApiError> {
    let SketchPlaceCommand::Set { sketch, occurrence } = command;
    doc.set_sketch_place(sketch, &occurrence)?;
    Ok(json!({}))
}
