// SPDX-License-Identifier: MIT
//! Movement levels of components (mitcad#5279; `reference/assemblies.md`, "Movement
//! levels of components"): the application's command `set_movement_level`,
//! which gives the document its window's level (Play, Joints, Full), and
//! the `movement_level` query.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::policy::Movement;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum MovementLevelCommand {
        "set_movement_level" => Set {
            /// `play`, `joints` or `full` (`free` an alias).
            level: String,
        },
    }
}

/// Runs `set_movement_level`: answers as the `movement_level` query.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: MovementLevelCommand,
) -> Result<Value, ApiError> {
    let MovementLevelCommand::Set { level } = command;
    let level = Movement::from_key(&level).ok_or_else(|| {
        ApiError(format!(
            "unknown movement level `{level}` (play, joints or full)"
        ))
    })?;
    doc.set_movement_level(level);
    Ok(query(doc))
}

/// The window's name of a level: `full` for free movement.
fn level_name(level: Movement) -> &'static str {
    match level {
        Movement::Free => "full",
        other => other.key(),
    }
}

/// The `movement_level` query: the window's `level` (`play`, `joints` or
/// `full`), the root's policy `movement` (`free`, `joints` or `play`) and
/// `highest`, the highest level the root's policy allows.
pub(crate) fn query<K: Kernel>(doc: &Document<K>) -> Value {
    let movement = doc.policy(ComponentUid::ROOT).movement;
    json!({
        "level": level_name(doc.movement_level()),
        "movement": movement.key(),
        "highest": level_name(movement),
    })
}
