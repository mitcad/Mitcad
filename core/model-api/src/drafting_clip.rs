// SPDX-License-Identifier: MIT
//! The drafting clipboard as JSON (mitcad#4750; `reference/drafting.md` "2D
//! drafting: measure, inquiry and the clipboard"): the query
//! `drafting_copy` gives entities of a space with what they need of its
//! tables as a clip, and the command `drafting_paste` pastes a clip into a
//! space of the same or another drawing, of the same or another design,
//! as one undo step. The command line's CopyClip, CopyBase and PasteClip
//! do the same by steps; `drafting_command_line`'s `clipboard` gives it a
//! clip from another design.
//!
//! Only the entities named are read: nothing here walks a whole space.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::clipboard::{self, Clip};
use mitcad_model::kernel::Kernel;

/// The `drafting_copy` query: entities of a space as a clip.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingCopyQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
    /// A sheet (from 0): its paper space; else the model space.
    #[serde(default)]
    sheet: Option<usize>,
    /// The entities to copy.
    handles: Vec<Handle>,
    /// The base point; the lower left corner of the entities' extents
    /// when left out.
    #[serde(default)]
    base: Option<[f64; 2]>,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingClipCommand {
        "drafting_paste" => Paste {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The clip, as `drafting_copy` or the command line's copy
            /// gave it.
            clip: Value,
            /// Where its base point goes; at the base point itself when
            /// left out.
            #[serde(default)]
            at: Option<[f64; 2]>,
        },
    }
}

/// Runs `drafting_copy`: the `clip`, and how many of the entities were
/// `left_out` (regions, viewports, entities MitCad does not read).
pub(crate) fn copy<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingCopyQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let id = drawing.space_id(query.sheet).map_err(ApiError)?;
    let Some(drafting) = drawing.drafting.get() else {
        return Err(ApiError(format!("{} has no entities", drawing.name)));
    };
    let Some(store) = drafting.space(&id) else {
        return Err(ApiError(format!("{} has no entities there", drawing.name)));
    };
    if let Some(missing) = query.handles.iter().find(|h| !store.contains(**h)) {
        return Err(ApiError(format!("the space has no entity {missing}")));
    }
    let base = match query.base {
        Some(base) => base,
        None => clipboard::lower_left(drafting, &id, &query.handles),
    };
    let clip = clipboard::copy(drafting, &id, &query.handles, base).map_err(ApiError)?;
    let left_out = clip.left_out;
    let clip = serde_json::to_value(&clip).map_err(|e| ApiError(e.to_string()))?;
    Ok(json!({"drawing": drawing.uid, "clip": clip, "left_out": left_out}))
}

/// Runs `drafting_paste`: the pasted entities' `handles` in draw order.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingClipCommand,
) -> Result<Value, ApiError> {
    let DraftingClipCommand::Paste {
        drawing,
        sheet,
        clip,
        at,
    } = command;
    let clip = Clip::from_json(clip).map_err(ApiError)?;
    let old = doc.find_drawing(&drawing)?;
    let uid = old.uid;
    let space = match sheet.and_then(|si| old.sheets.get(si)) {
        Some(s) => format!("the paper space of {}", s.name),
        None => "the model space".to_owned(),
    };
    let label = match clip.entities.len() {
        1 => format!("Paste an entity into {space} of {}", old.name),
        n => format!("Paste {n} entities into {space} of {}", old.name),
    };
    let mut changed = old.clone();
    // The space made when it has none yet.
    changed.space_mut(sheet).map_err(ApiError)?;
    let id = changed.space_id(sheet).map_err(ApiError)?;
    let drafting = changed.drafting_for_commands().map_err(ApiError)?;
    let handles =
        clipboard::paste(drafting, &id, &clip, at.unwrap_or(clip.base)).map_err(ApiError)?;
    doc.set_drawing(uid, label, changed)?;
    let handles: Vec<String> = handles.iter().map(Handle::to_string).collect();
    Ok(json!({"drawing": uid, "handles": handles}))
}
