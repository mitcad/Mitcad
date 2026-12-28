// SPDX-License-Identifier: MIT
//! Assembly Pose (mitcad#3494, `mitcad_model::Document::pose_occurrence`;
//! see `reference/assemblies.md`, "Assembly Pose"): `set_assembly_pose`,
//! `pose_occurrence`, `reset_assembly_pose` and `pose_by_move`; and a
//! drag's `pose_occurrences`, which `undo_pose` and `redo_pose` take back
//! and make again (mitcad#7378). Each occurrence of the `components`
//! query's tree has its `assembly_pose`. None is an undo step or a timeline
//! feature, and no file keeps a pose.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::components::{TransformInput, placement_by};
use super::dispatch::named_enum;
use super::prelude::*;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, PoseStepTaken};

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
        /// Occurrences moved together by `by`, a drag's release: one step
        /// of the poses' history (mitcad#7378).
        "pose_occurrences" => PoseSeveral {
            occurrences: Vec<String>,
            #[serde(deserialize_with = "placement_by")]
            by: TransformInput,
        },
        /// The newest drag's poses taken back, or those of `step`.
        "undo_pose" => UndoPose {
            #[serde(default)]
            step: Option<u64>,
        },
        /// The drag taken back last made again.
        "redo_pose" => RedoPose {},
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

/// What `undo_pose` and `redo_pose` answer: null for both when there was
/// nothing to take.
fn taken_json(taken: Option<PoseStepTaken>) -> Value {
    json!({
        "label": taken.as_ref().map(|t| t.label.as_str()),
        "step": taken.as_ref().map(|t| t.step),
        "occurrences": taken.map(|t| t.occurrences).unwrap_or_default(),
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
        AssemblyPoseCommand::PoseSeveral { occurrences, by } => {
            let paths = occurrences
                .iter()
                .map(|text| path_of(doc, text))
                .collect::<Result<Vec<_>, _>>()?;
            let by = by.transform()?;
            let step = doc.pose_occurrences(&paths, &by)?;
            let states: Vec<Value> = paths.iter().map(|path| state_json(doc, path)).collect();
            Ok(json!({"step": step, "occurrences": states}))
        }
        AssemblyPoseCommand::UndoPose { step } => Ok(taken_json(match step {
            Some(step) => doc.take_back_pose(step)?,
            None => doc.undo_pose()?,
        })),
        AssemblyPoseCommand::RedoPose {} => Ok(taken_json(doc.redo_pose()?)),
    }
}
