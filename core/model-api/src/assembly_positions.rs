// SPDX-License-Identifier: MIT
//! Positions of an assembly (mitcad#3395, `mitcad_model::assembly_positions`
//! and `mitcad_model::Document::capture_assembly_position`; see `reference/assemblies.md`,
//! "Positions of an assembly"): `capture_assembly_position`,
//! `recapture_assembly_position`, `rename_assembly_position`,
//! `delete_assembly_position`, `show_assembly_position`,
//! `set_projection_position` and the
//! `assembly_positions` query. A projection is made in a Position with
//! `sketch.project`'s `position`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::assembly_positions::AssemblyPosition;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum PositionCommand {
        /// Capture Position: the joints' values and the parameters
        /// (`parameters` by name; the configuration's options when left
        /// out) kept under a name (`Position1`, ... when left out).
        "capture_assembly_position" => Capture {
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            parameters: Option<Vec<String>>,
        },
        /// A Position captured again where the design is now, its id and
        /// name kept.
        "recapture_assembly_position" => CaptureAgain {
            position: String,
            #[serde(default)]
            parameters: Option<Vec<String>>,
        },
        "rename_assembly_position" => Rename {
            position: String,
            new_name: String,
        },
        "delete_assembly_position" => Delete {
            position: String,
        },
        /// Show Position: the design driven to a Position's values.
        "show_assembly_position" => Show {
            position: String,
        },
        /// The Position a sketch's projection sees its source in, changed;
        /// `position` left out or null: the design as it is.
        "set_projection_position" => SetProjection {
            sketch: FeatureUid,
            projection: usize,
            #[serde(default)]
            position: Option<String>,
        },
    }
}

/// A Position in a command's answer and the `assembly_positions` query:
/// its id, name, joints (with their names), parameters and the sketches
/// that use it.
fn position_json<K: Kernel>(doc: &Document<K>, position: &AssemblyPosition) -> Value {
    let joints: Vec<Value> = position
        .joints
        .iter()
        .map(|j| {
            let name = doc
                .state()
                .entry(j.joint)
                .map_or_else(String::new, |e| e.name.clone());
            let mut entry =
                json!({"joint": j.joint, "name": name, "motion": j.motion, "value": j.value});
            // A flexible occurrence's own value (mitcad#3705): the
            // occurrence and its name.
            if let Some(o) = j.occurrence {
                entry["occurrence"] = json!(o);
                entry["occurrence_name"] = json!(doc.assembly().occurrence_name(o));
            }
            entry
        })
        .collect();
    let parameters: Vec<Value> = position
        .parameters
        .iter()
        .map(|p| match (&p.value, &p.text) {
            (Some(value), _) => json!({"name": p.name, "value": value}),
            (None, text) => json!({"name": p.name, "text": text}),
        })
        .collect();
    json!({
        "id": position.id,
        "name": position.name,
        "joints": joints,
        "parameters": parameters,
        "users": doc.position_users(position.id),
    })
}

/// The `assembly_positions` query: every saved Position in its order.
pub(crate) fn positions_json<K: Kernel>(doc: &Document<K>) -> Value {
    let positions: Vec<Value> = doc
        .assembly_positions()
        .iter()
        .map(|p| position_json(doc, p))
        .collect();
    json!({ "positions": positions })
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: PositionCommand,
) -> Result<Value, ApiError> {
    match command {
        PositionCommand::Capture { name, parameters } => {
            let position = doc.capture_assembly_position(name.as_deref(), parameters.as_deref())?;
            Ok(position_json(doc, &position))
        }
        PositionCommand::CaptureAgain {
            position,
            parameters,
        } => {
            let position = doc.recapture_assembly_position(&position, parameters.as_deref())?;
            Ok(position_json(doc, &position))
        }
        PositionCommand::Rename { position, new_name } => {
            doc.rename_assembly_position(&position, &new_name)?;
            let position = doc.assembly_position(new_name.trim())?.clone();
            Ok(position_json(doc, &position))
        }
        PositionCommand::Delete { position } => {
            let id = doc.assembly_position(&position)?.id;
            doc.delete_assembly_position(&position)?;
            Ok(json!({"deleted": id, "users": doc.position_users(id)}))
        }
        PositionCommand::Show { position } => {
            doc.show_assembly_position(&position)?;
            let position = doc.assembly_position(&position)?.clone();
            Ok(position_json(doc, &position))
        }
        PositionCommand::SetProjection {
            sketch,
            projection,
            position,
        } => {
            let report = doc.set_projection_position(sketch, projection, position.as_deref())?;
            Ok(json!({
                "sketch": sketch,
                "projection": projection,
                "position": position,
                "warnings": report.warnings,
            }))
        }
    }
}
