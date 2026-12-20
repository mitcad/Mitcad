// SPDX-License-Identifier: MIT
//! Dynamic blocks and external references of 2D drafting (mitcad#4755;
//! `reference/drafting.md` "2D drafting", "Dynamic blocks and external
//! references"): `drafting_attach_xref` attaches a DXF or DWG file's
//! drawing as an external reference and places a reference of it,
//! `drafting_reload_xref` reads it again, `drafting_bind_xref` makes it a
//! block of the drawing (its entries kept apart or merged by name) and
//! `drafting_detach_xref` takes it out with its references. Each is one
//! undo step. The query `drafting_xrefs` lists a drawing's external
//! references with their stored paths and whether the files are there;
//! `drafting_dynamic_blocks` lists its dynamic blocks' parameters,
//! actions, grips and visibility states, and the state references show;
//! `drafting_set_visibility_state` sets the state a reference shows.
//!
//! The work is the drafting crate's (`mitcad_drafting::xref` and
//! `mitcad_drafting::dynamic`). Paths are stored relative to the design's
//! folder (`base`, which the app gives) where the file is on its drive.
//! An attached or reloaded drawing comes with its own attachments as
//! nested references, placed by its base point (mitcad#5192); the answer's
//! `nested` counts them and `notes` says in words which were not found.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::blocks::{InsertSpec, block_named};
use mitcad_model::drafting::dynamic::{dynamic_blocks, reference, set_visibility_state};
use mitcad_model::drafting::space::Drafting;
use mitcad_model::drafting::xref::{self, BindMode, Loaded, ReadReference, is_xref};
use mitcad_model::drafting::{EntityKind, Handle};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingXrefCommand {
        "drafting_attach_xref" => Attach {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The drawing file to attach (`.dxf` or `.dwg`); a relative
            /// path is against `base`.
            path: String,
            /// The design's folder: the path is stored relative to it.
            #[serde(default)]
            base: Option<String>,
            /// The reference's name; left out, the file's name.
            #[serde(default)]
            name: Option<String>,
            /// Attached as an overlay.
            #[serde(default)]
            overlay: bool,
            /// A sheet (from 0): the reference is placed in its paper
            /// space; else in the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// Where the drawing's origin is placed; left out, at the
            /// origin.
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// Its scale; left out, 1.
            #[serde(default)]
            scale: Option<f64>,
            /// Radians, counter-clockwise.
            #[serde(default)]
            rotation: f64,
        },
        "drafting_reload_xref" => Reload {
            drawing: String,
            /// The external reference, by name or handle.
            xref: String,
            /// The design's folder a relative path is against.
            #[serde(default)]
            base: Option<String>,
        },
        "drafting_bind_xref" => Bind {
            drawing: String,
            xref: String,
            /// `bind` (the default): its entries kept apart as
            /// `<reference>$0$<name>`; `insert`: merged by name, its file
            /// read again.
            #[serde(default)]
            mode: BindMode,
            #[serde(default)]
            base: Option<String>,
        },
        "drafting_detach_xref" => Detach {
            drawing: String,
            xref: String,
        },
        "drafting_set_visibility_state" => SetVisibilityState {
            drawing: String,
            /// A dynamic block's reference.
            reference: Handle,
            /// The visibility state, by its name (any case).
            state: String,
            /// A sheet (from 0): the reference is in its paper space; else
            /// in the model space.
            #[serde(default)]
            sheet: Option<usize>,
        },
    }
}

/// The `drafting_xrefs` query: a drawing's external references.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingXrefsQuery {
    drawing: String,
    /// The design's folder relative paths are against.
    #[serde(default)]
    base: Option<String>,
}

/// The `drafting_dynamic_blocks` query: a drawing's dynamic blocks and
/// the state references show.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingDynamicBlocksQuery {
    drawing: String,
    /// A sheet (from 0): `references` are in its paper space; else in the
    /// model space.
    #[serde(default)]
    sheet: Option<usize>,
    /// Block references whose dynamic block and visibility state to give.
    #[serde(default)]
    references: Vec<Handle>,
}

/// The design's folder, absolute.
fn folder(base: Option<&str>) -> Option<PathBuf> {
    base.map(|b| std::path::absolute(b).unwrap_or_else(|_| PathBuf::from(b)))
}

/// A drawing file read for an external reference, with its nested
/// references.
fn read_drawing(path: &Path) -> Result<ReadReference, ApiError> {
    xref::read_reference(path).map_err(ApiError)
}

/// An external reference of a drawing, by name or handle.
fn xref_named(d: &Drafting, text: &str) -> Result<(Handle, String, String), ApiError> {
    let block = block_named(&d.tables, text)
        .and_then(|h| d.tables.blocks.get(h))
        .ok_or_else(|| ApiError(format!("the drawing has no block {text}")))?;
    if !is_xref(block) {
        return Err(ApiError(format!(
            "the block {} is not an external reference",
            block.name
        )));
    }
    Ok((block.handle, block.name.clone(), block.xref_path.clone()))
}

fn loaded_json(loaded: &Loaded) -> Value {
    json!({
        "xref": loaded.block,
        "entities": loaded.entities,
        "left_out": loaded.left_out,
    })
}

/// Runs an external reference command as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingXrefCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingXrefCommand::Attach {
            drawing,
            path,
            base,
            name,
            overlay,
            sheet,
            at,
            scale,
            rotation,
        } => {
            let base = folder(base.as_deref());
            let file = xref::resolved(&path, base.as_deref());
            let file = std::path::absolute(&file).unwrap_or(file);
            let read = read_drawing(&file)?;
            let stored = xref::stored_path(&file, base.as_deref());
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let drawing_name = old.name.clone();
            let mut changed = old.clone();
            changed.space_mut(sheet).map_err(ApiError)?;
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let name = match name {
                Some(name) => name,
                None => xref::free_name(drafting, &file).ok_or_else(|| {
                    ApiError("the file's name cannot be a block's: give a name".to_owned())
                })?,
            };
            let source = &read.drafting;
            let loaded =
                xref::attach(drafting, &name, &stored, source, overlay).map_err(ApiError)?;
            xref::edit::set_stamp(drafting, loaded.block, &read.stamp);
            let mut spec = InsertSpec::at(loaded.block, at.unwrap_or([0.0, 0.0]));
            let scale = scale.unwrap_or(1.0);
            spec.scale = [scale, scale];
            spec.rotation = rotation;
            let common = drafting.new_common();
            let placed = drafting
                .insert_block(&id, common, &spec)
                .map_err(ApiError)?;
            let label = format!("Attach the drawing {name} to {drawing_name}");
            doc.set_drawing(uid, label, changed)?;
            let mut result = loaded_json(&loaded);
            result["drawing"] = json!(uid);
            result["name"] = json!(name);
            result["path"] = json!(stored);
            result["reference"] = json!(placed);
            result["nested"] = json!(read.nested);
            result["notes"] = json!(read.all_notes());
            Ok(result)
        }
        DraftingXrefCommand::Reload {
            drawing,
            xref: text,
            base,
        } => {
            let base = folder(base.as_deref());
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let (block, name, path) = xref_named(drafting, &text)?;
            let read = read_drawing(&xref::resolved(&path, base.as_deref()))?;
            let loaded = xref::reload(drafting, block, &read.drafting).map_err(ApiError)?;
            xref::edit::set_stamp(drafting, block, &read.stamp);
            let label = format!("Reload the external reference {name}");
            doc.set_drawing(uid, label, changed)?;
            let mut result = loaded_json(&loaded);
            result["drawing"] = json!(uid);
            result["nested"] = json!(read.nested);
            result["notes"] = json!(read.all_notes());
            Ok(result)
        }
        DraftingXrefCommand::Bind {
            drawing,
            xref: text,
            mode,
            base,
        } => {
            let base = folder(base.as_deref());
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let (block, name, path) = xref_named(drafting, &text)?;
            let source = match mode {
                BindMode::Bind => None,
                BindMode::Insert => {
                    let read = read_drawing(&xref::resolved(&path, base.as_deref()))?;
                    Some(read.drafting)
                }
            };
            let loaded = xref::bind(drafting, block, mode, source.as_ref()).map_err(ApiError)?;
            let label = format!("Bind the external reference {name}");
            doc.set_drawing(uid, label, changed)?;
            let mut result = loaded_json(&loaded);
            result["drawing"] = json!(uid);
            result["block"] = json!(name);
            Ok(result)
        }
        DraftingXrefCommand::Detach {
            drawing,
            xref: text,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let (block, name, _) = xref_named(drafting, &text)?;
            let references = xref::detach(drafting, block).map_err(ApiError)?;
            let label = format!("Detach the external reference {name}");
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "xref": block, "references": references}))
        }
        DraftingXrefCommand::SetVisibilityState {
            drawing,
            reference,
            state,
            sheet,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let set = set_visibility_state(drafting, &id, reference, &state).map_err(ApiError)?;
            let label = format!("Set the visibility state {}", set.state);
            doc.set_drawing(uid, label, changed)?;
            let mut result = json!(set);
            result["drawing"] = json!(uid);
            Ok(result)
        }
    }
}

/// Runs the `drafting_xrefs` query: each external reference's `name`,
/// `handle`, stored `path`, `overlay`, how many `entities` it holds, and
/// whether its file is `found` (against `base` when relative).
pub(crate) fn xrefs<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingXrefsQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let Some(drafting) = drawing.drafting.get() else {
        return Ok(json!({"drawing": drawing.uid, "xrefs": []}));
    };
    let base = folder(query.base.as_deref());
    // Each reference of an external reference in the spaces with its clip
    // (mitcad#5215).
    let mut placed: std::collections::BTreeMap<Handle, Vec<Value>> = Default::default();
    let spaces = std::iter::once((Value::Null, &drafting.model))
        .chain(drafting.papers.iter().map(|(k, s)| (json!(k), s)));
    for (space, store) in spaces {
        for e in store.iter() {
            if let EntityKind::Insert(insert) = &e.kind
                && drafting
                    .tables
                    .blocks
                    .get(insert.block)
                    .is_some_and(is_xref)
            {
                placed.entry(insert.block).or_default().push(json!({
                    "handle": e.handle,
                    "paper": space,
                    "clip": e.common.xclip.as_deref(),
                }));
            }
        }
    }
    let xrefs: Vec<Value> = drafting
        .tables
        .blocks
        .iter()
        .filter(|b| is_xref(b))
        .map(|b| {
            let file = xref::resolved(&b.xref_path, base.as_deref());
            // Writable: the file and its folder (mitcad#5215).
            let writable = file.is_file()
                && std::fs::metadata(&file).is_ok_and(|m| !m.permissions().readonly())
                && file
                    .parent()
                    .and_then(|f| std::fs::metadata(f).ok())
                    .is_some_and(|m| !m.permissions().readonly());
            json!({
                "name": b.name,
                "handle": b.handle,
                "path": b.xref_path,
                "overlay": b.overlay,
                "entities": b.entities.len(),
                "found": file.is_file(),
                "writable": writable,
                "references": placed.remove(&b.handle).unwrap_or_default(),
            })
        })
        .collect();
    Ok(json!({
        "drawing": drawing.uid,
        "xrefs": xrefs,
        "clip_frame": mitcad_model::drafting::xref::clip::clip_frame(&drafting.header),
        "editing": super::drafting_xref_edit::editing_json(drafting.block_edit()),
    }))
}

/// Runs the `drafting_dynamic_blocks` query: each dynamic block as
/// `mitcad_drafting::dynamic::DynamicBlock` writes it, and for each of
/// `references` that is a dynamic block's reference, its block, the
/// anonymous block it shows it as and its visibility state.
pub(crate) fn dynamic<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingDynamicBlocksQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let Some(drafting) = drawing.drafting.get() else {
        return Ok(json!({"drawing": drawing.uid, "blocks": [], "references": []}));
    };
    let blocks = serde_json::to_value(dynamic_blocks(drafting))
        .map_err(|e| ApiError(format!("the dynamic blocks could not be written: {e}")))?;
    let id = drawing.space_id(query.sheet).map_err(ApiError)?;
    let references: Vec<Value> = match drafting.space(&id) {
        Some(store) => query
            .references
            .iter()
            .filter_map(|h| store.get(*h))
            .filter_map(|e| reference(drafting, e))
            .map(|r| json!(r))
            .collect(),
        None => Vec::new(),
    };
    Ok(json!({"drawing": drawing.uid, "blocks": blocks, "references": references}))
}
