// SPDX-License-Identifier: MIT
//! Assembly Pose (mitcad#3494, `mitcad_model::Document::pose_occurrence`;
//! see `reference/assemblies.md`, "Assembly Pose"): `set_assembly_pose`,
//! `pose_occurrence`, `reset_assembly_pose` and `pose_by_move`. Each
//! occurrence of the `components` query's tree has its `assembly_pose`.
//! None is an undo step or a timeline feature, and no file keeps a pose.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::components::{TransformInput, placement_by};
use super::dispatch::named_enum;
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum AssemblyPoseCommand {
        /// An occurrence's Assembly Pose on or off for the session.
        "set_assembly_pose" => Set {
            occurrence: String,
            on: bool,
        },
        /// An occurrence moved by `by` (design coordinates) from where it
        /// is shown, for the session.
        "pose_occurrence" => Pose {
            occurrence: String,
            /// Its refusals name `by` (mitcad#4403).
            #[serde(deserialize_with = "placement_by")]
            by: TransformInput,
        },
        /// An occurrence's pose taken away.
        "reset_assembly_pose" => Reset {
            occurrence: String,
        },
        /// The occurrences a `move_occurrence` definition moves, posed
        /// where it would put them, the Move not added.
        "pose_by_move" => PoseByMove {
            def: Box<FeatureDef<ValueInput>>,
            #[serde(default)]
            component: Option<String>,
        },
    }
}

/// The path from the root an occurrence text names (`O1/O4`,
/// `Arm:1/Pin:2`, or one occurrence's uid or name).
fn path_of<K: Kernel>(doc: &Document<K>, text: &str) -> Result<Vec<OccurrenceUid>, ApiError> {
    doc.assembly()
        .find_path(text)
        .filter(|path| !path.is_empty())
        .ok_or_else(|| ApiError(format!("no occurrence {text}")))
}

/// What the answer says of an occurrence: its path and Assembly Pose.
fn state_json<K: Kernel>(doc: &Document<K>, path: &[OccurrenceUid]) -> Value {
    let uid = *path.last().expect("a path");
    let state = doc.assembly_pose(uid);
    json!({
        "occurrence": doc.assembly().path_name(path),
        "assembly_pose": {"on": state.on, "posed": state.posed, "joined": state.joined},
    })
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: AssemblyPoseCommand,
) -> Result<Value, ApiError> {
    match command {
        AssemblyPoseCommand::Set { occurrence, on } => {
            let path = path_of(doc, &occurrence)?;
            doc.set_assembly_pose(*path.last().expect("a path"), on)?;
            Ok(state_json(doc, &path))
        }
        AssemblyPoseCommand::Pose { occurrence, by } => {
            let path = path_of(doc, &occurrence)?;
            let by = by.transform()?;
            doc.pose_occurrence(&path, &by)?;
            Ok(state_json(doc, &path))
        }
        AssemblyPoseCommand::Reset { occurrence } => {
            let path = path_of(doc, &occurrence)?;
            let reset = doc.reset_assembly_pose(*path.last().expect("a path"))?;
            let mut answer = state_json(doc, &path);
            answer["reset"] = json!(reset);
            Ok(answer)
        }
        AssemblyPoseCommand::PoseByMove { def, component } => {
            let component = component
                .as_deref()
                .map(|c| doc.component_ref(c))
                .transpose()?;
            let posed = doc.pose_by_move(&def, component)?;
            let a = doc.assembly();
            let names: Vec<String> = posed.iter().map(|o| a.occurrence_name(*o)).collect();
            Ok(json!({"posed": posed, "names": names}))
        }
    }
}
