// SPDX-License-Identifier: MIT
//! External references clipped, opened and edited in place in 2D drafting
//! (mitcad#5215; `reference/drafting.md` "2D drafting: references clipped, opened
//! and edited in place"): `drafting_clip_xref` gives a block reference or
//! an external reference a clip boundary (a rectangle or a polygon in the
//! space's coordinates, kept in the reference's block coordinates), turns
//! it on or off, inverts it, deletes it or draws it as a polyline;
//! `drafting_set_clip_frame` sets the drawing's clip frame;
//! `drafting_edit_xref` opens a reference (or one nested in it) for
//! editing in place, its file checked first when `base` is given;
//! `drafting_close_xref_edit` saves it back into its file (`save`, the
//! default: file IO, `base` needed) or discards it. Each is one undo step;
//! undoing a save does not unwrite the file (its `.bak` keeps the previous
//! content). The query `drafting_xref_file` gives the file Open Reference
//! opens.
//!
//! The work is `mitcad_drafting::xref::clip`'s and
//! `mitcad_drafting::xref::edit`'s, which the command line calls too.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::space::Drafting;
use mitcad_model::drafting::xref::clip::{
    self, Boundary, ClipFrame, boundary_polyline, delete_clip, set_clip, set_clip_on,
};
use mitcad_model::drafting::xref::edit;
use mitcad_model::drafting::xref::{XrefFiles, is_xref};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingXrefEditCommand {
        "drafting_clip_xref" => Clip {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): the reference is in its paper space; else
            /// in the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The block reference or external reference, by its handle.
            reference: Handle,
            /// A new boundary in the space's coordinates: two points (a
            /// rectangle's corners) or three and more (a polygon); it
            /// replaces an old one.
            #[serde(default)]
            boundary: Option<Vec<[f64; 2]>>,
            /// Keeps what lies outside the boundary; with no new boundary,
            /// the reference's own boundary inverted or not.
            #[serde(default)]
            invert: Option<bool>,
            /// Clipping on or off, the boundary kept.
            #[serde(default)]
            on: Option<bool>,
            /// Takes the boundary out.
            #[serde(default)]
            delete: bool,
            /// Draws the boundary as a closed polyline on the current layer.
            #[serde(default)]
            generate_polyline: bool,
        },
        "drafting_set_clip_frame" => ClipFrameSet {
            drawing: String,
            /// `hidden` (not shown), `plotted` (shown and plotted) or
            /// `shown` (shown, not plotted).
            frame: ClipFrame,
        },
        "drafting_edit_xref" => Edit {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The external reference picked, by its handle in the space.
            reference: Handle,
            /// The nested references under it to go through, outermost
            /// first, by their handles in the blocks holding them; the
            /// last one is edited.
            #[serde(default)]
            nested: Vec<Handle>,
            /// The design's folder: the reference's file is checked
            /// (found, writable, not changed since it was loaded) and its
            /// handles paired. File IO: the app gives it.
            #[serde(default)]
            base: Option<String>,
            /// Drawing files open in the app's tabs with changes not saved.
            #[serde(default)]
            unsaved: Vec<String>,
        },
        "drafting_close_xref_edit" => Close {
            drawing: String,
            /// Save (the default): written back into the reference's file;
            /// false discards the changes and writes nothing.
            #[serde(default = "yes")]
            save: bool,
            /// The design's folder; Save needs it (file IO).
            #[serde(default)]
            base: Option<String>,
            /// Saves also when 3D content of a `.dwg` cannot be put back
            /// into it unchanged, without it (mitcad#6601); else such a
            /// save is refused, nothing written.
            #[serde(default)]
            leave_out_bodies: bool,
        },
    }
}

fn yes() -> bool {
    true
}

/// The `drafting_xref_file` query: the file Open Reference opens.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingXrefFileQuery {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    /// The reference picked, by its handle in the space.
    #[serde(default)]
    reference: Option<Handle>,
    /// The nested references under it, outermost first.
    #[serde(default)]
    nested: Vec<Handle>,
    /// An external reference by its name, instead of `reference`.
    #[serde(default)]
    xref: Option<String>,
    /// The design's folder relative paths are against.
    #[serde(default)]
    base: Option<String>,
}

/// The files a command may read and write: against the design's folder.
fn files(base: Option<&str>, unsaved: &[String]) -> Option<XrefFiles> {
    let base = base?;
    let folder = (!base.trim().is_empty())
        .then(|| std::path::absolute(base.trim()).unwrap_or_else(|_| PathBuf::from(base.trim())));
    Some(XrefFiles {
        folder,
        unsaved: unsaved.iter().map(PathBuf::from).collect(),
        ..XrefFiles::default()
    })
}

/// A reference's clip as the answer gives it; null without one.
fn clip_json(d: &Drafting, id: &mitcad_model::drafting::SpaceId, h: Handle) -> Value {
    d.space(id)
        .and_then(|s| s.get(h))
        .and_then(|e| e.common.xclip.as_deref())
        .map_or(Value::Null, |c| json!(c))
}

/// Runs a command of this family as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingXrefEditCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingXrefEditCommand::Clip {
            drawing,
            sheet,
            reference,
            boundary,
            invert,
            on,
            delete,
            generate_polyline,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let d = changed.drafting_mut().map_err(ApiError)?;
            let mut polyline = None;
            let label = if delete {
                delete_clip(d, &id, reference).map_err(ApiError)?;
                "Delete the clip boundary".to_owned()
            } else if let Some(points) = boundary {
                let boundary = match points.as_slice() {
                    [a, b] => Boundary::Rectangle(*a, *b),
                    _ => Boundary::Polygon(points),
                };
                set_clip(d, &id, reference, &boundary, invert.unwrap_or(false))
                    .map_err(ApiError)?;
                if on == Some(false) {
                    set_clip_on(d, &id, reference, false).map_err(ApiError)?;
                }
                "Clip the reference".to_owned()
            } else if generate_polyline {
                polyline = Some(boundary_polyline(d, &id, reference).map_err(ApiError)?);
                "Draw the clip boundary as a polyline".to_owned()
            } else {
                if let Some(on) = on {
                    set_clip_on(d, &id, reference, on).map_err(ApiError)?;
                }
                if let Some(inverted) = invert {
                    clip::set_clip_inverted(d, &id, reference, inverted).map_err(ApiError)?;
                }
                if on.is_none() && invert.is_none() {
                    return Err(ApiError(
                        "drafting_clip_xref takes a boundary, on, invert, delete or \
                         generate_polyline"
                            .to_owned(),
                    ));
                }
                "Change the clip of the reference".to_owned()
            };
            let clip = clip_json(d, &id, reference);
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({
                "drawing": uid,
                "reference": reference,
                "clip": clip,
                "polyline": polyline,
            }))
        }
        DraftingXrefEditCommand::ClipFrameSet { drawing, frame } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let d = changed.drafting_mut().map_err(ApiError)?;
            clip::set_clip_frame(d.header_mut(), frame);
            doc.set_drawing(uid, "Set the clip frame".to_owned(), changed)?;
            Ok(json!({"drawing": uid, "frame": frame}))
        }
        DraftingXrefEditCommand::Edit {
            drawing,
            sheet,
            reference,
            nested,
            base,
            unsaved,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            changed.space_mut(sheet).map_err(ApiError)?;
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let d = changed.drafting_for_commands().map_err(ApiError)?;
            let mut chain = vec![reference];
            chain.extend(nested);
            match files(base.as_deref(), &unsaved) {
                Some(files) => edit::open_edit(d, &id, &chain, &files),
                None => edit::open_edit_unchecked(d, &id, &chain),
            }
            .map_err(ApiError)?;
            let editing = d.block_edit().cloned();
            let name = editing
                .as_ref()
                .and_then(|e| e.xref.as_ref())
                .map(|x| x.name.clone())
                .unwrap_or_default();
            let label = format!("Edit the external reference {name} in place");
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "editing": editing_json(editing.as_ref())}))
        }
        DraftingXrefEditCommand::Close {
            drawing,
            save,
            base,
            leave_out_bodies,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let d = changed.drafting_for_commands().map_err(ApiError)?;
            let files = files(base.as_deref(), &[]);
            let saved = edit::close_edit_or_ask(d, save, files.as_ref(), leave_out_bodies)
                .map_err(|why| match why {
                    edit::NotSaved::Refused(why) => ApiError(why),
                    edit::NotSaved::AsksAboutBodies(why) => ApiError(format!(
                        "{why} To save without it, give leave_out_bodies true."
                    )),
                })?;
            let label = match &saved {
                Some(saved) => format!("Save the external reference {}", saved.name),
                None => "Discard the changes of the external reference".to_owned(),
            };
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "saved": saved}))
        }
    }
}

/// A reference edited in place as the answers give it: its block, name,
/// path, the reference picked and how many entities it works on; null for
/// none (or a block edited, which `drafting_blocks` gives).
pub(crate) fn editing_json(edit: Option<&mitcad_model::drafting::BlockEdit>) -> Value {
    let Some(edit) = edit else {
        return Value::Null;
    };
    let Some(xref) = &edit.xref else {
        return Value::Null;
    };
    json!({
        "block": edit.block,
        "name": xref.name,
        "path": xref.path,
        "reference": edit.reference,
        "working": edit.working.len(),
    })
}

/// Runs the `drafting_xref_file` query: the `file` Open Reference opens
/// (absolute), refused in words when it is not found.
pub(crate) fn xref_file<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingXrefFileQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let Some(d) = drawing.drafting.get() else {
        return Err(ApiError("the drawing has no 2D drafting".to_owned()));
    };
    let files = files(Some(query.base.as_deref().unwrap_or("")), &[]).unwrap_or_default();
    let file = match (&query.xref, query.reference) {
        (Some(name), _) => {
            let block = mitcad_model::drafting::blocks::block_named(&d.tables, name)
                .filter(|h| d.tables.blocks.get(*h).is_some_and(is_xref))
                .ok_or_else(|| ApiError(format!("the drawing has no external reference {name}")))?;
            edit::file_of_block(d, block, &files)
        }
        (None, Some(reference)) => {
            let id = drawing.space_id(query.sheet).map_err(ApiError)?;
            let mut chain = vec![reference];
            chain.extend(query.nested.iter().copied());
            edit::reference_file(d, &id, &chain, &files)
        }
        (None, None) => {
            return Err(ApiError(
                "drafting_xref_file takes a reference or an xref".to_owned(),
            ));
        }
    }
    .map_err(ApiError)?;
    Ok(json!({"drawing": drawing.uid, "file": file}))
}
