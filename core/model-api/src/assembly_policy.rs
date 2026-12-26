// SPDX-License-Identifier: MIT
//! An assembly's own construction geometry and patterns (mitcad#3657, see
//! `reference/assemblies.md`, "Datums and patterns of components in an assembly"): the
//! commands `release_pattern_copy`, run by `Document::release_pattern_copy`,
//! and `freeze_datum`, run by `Document::freeze_datum`.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::components::ComponentsCrateOps;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum AssemblyPolicyCommand {
        "release_pattern_copy" => ReleasePatternCopy {
            /// The copy: an occurrence by uid (`O7`), name (`Bolt:3`) or
            /// path from the root (`O1/O7`).
            occurrence: String,
        },
        "freeze_datum" => FreezeDatum {
            /// The construction plane, axis or point.
            feature: FeatureUid,
        },
    }
}

/// Runs the command. `release_pattern_copy` answers the occurrence, its
/// name and the pattern it no longer belongs to; `freeze_datum` the
/// feature.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: AssemblyPolicyCommand,
) -> Result<Value, ApiError> {
    match command {
        AssemblyPolicyCommand::ReleasePatternCopy { occurrence } => {
            let uid = doc.occurrence_ref(&occurrence)?;
            let pattern = doc
                .assembly()
                .occurrence(uid)
                .and_then(|o| o.pattern.as_ref())
                .map(|p| p.feature.to_string());
            doc.release_pattern_copy(uid)?;
            Ok(json!({
                "occurrence": uid,
                "name": doc.assembly().occurrence_name(uid),
                "pattern": pattern,
            }))
        }
        AssemblyPolicyCommand::FreezeDatum { feature } => {
            doc.freeze_datum(feature)?;
            Ok(json!({"feature": feature.to_string()}))
        }
    }
}
