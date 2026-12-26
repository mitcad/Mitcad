// SPDX-License-Identifier: MIT
//! The `switch_board` command and the `board_states` query
//! (`reference/manufacturing.md`, "Flatten Board and Bend Again"; the model
//! is `mitcad_model::document::board_switch`): a board that a Bend Board
//! bent, switched between flat and bent.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, add_remark_notices};
use mitcad_model::features::board_state::BoardShape;
use mitcad_model::ids::BodyUid;
use mitcad_model::internal::document::remark_notices;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, Switched};
use mitcad_model_cam::prelude::CamCommands;

/// The shape a board is switched to.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Shape {
    Flat,
    Bent,
}

/// The `board_states` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BoardStatesQuery {}

/// The `switch_board` command.
pub(super) fn switch_board<K: Kernel>(
    doc: &mut Document<K>,
    body: BodyUid,
    to: Shape,
) -> Result<Value, ApiError> {
    let to = match to {
        Shape::Flat => BoardShape::Flat,
        Shape::Bent => BoardShape::Bent,
    };
    Ok(
        match doc.switch_board(body, to, |doc, body| doc.cam_holds_version(body))? {
            Switched::Removed(uid) => json!({"removed": uid}),
            Switched::Added(added) => {
                // (One that would fail is refused, not added.)
                let mut reply = json!({"added": added.uid, "status": "ok"});
                // As `add_feature` gives them.
                let warnings = doc.warnings(added.uid);
                if !warnings.is_empty() {
                    reply["warnings"] = json!(warnings);
                }
                add_remark_notices(
                    &mut reply,
                    &remark_notices(doc.remarks(added.uid), added.uid),
                );
                reply
            }
        },
    )
}

/// The `board_states` query.
pub(super) fn board_states_json<K: Kernel>(doc: &Document<K>) -> Value {
    let states = doc.board_states().into_iter().map(|state| {
        let shape = match state.shape {
            BoardShape::Flat => "flat",
            BoardShape::Bent => "bent",
        };
        json!({"body": state.body, "shape": shape, "last_switch": state.last_switch})
    });
    Value::Array(states.collect())
}
