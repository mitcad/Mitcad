// SPDX-License-Identifier: MIT
//! Blocks of 2D drafting (mitcad#4747; `reference/drafting.md` "2D drafting",
//! "Blocks"): `drafting_define_block` makes a block of entities of a
//! space, `drafting_insert_block` inserts a reference (scaled, turned, an
//! array) with its attributes' values, `drafting_set_attributes` changes
//! them, `drafting_explode` breaks references into their blocks' entities,
//! `drafting_edit_block` and `drafting_close_block` edit a block in place.
//! Each is one undo step. The query `drafting_blocks` lists a drawing's
//! blocks with their attribute definitions, the blocks they hold and the
//! block being edited.
//!
//! Since mitcad#5810 (`reference/drafting.md` "2D drafting: a block from
//! a list or a file"): `drafting_insert_block` with `file` takes the block
//! from a `.dxf`, `.dwg` or `.mitcad` file, copied into the drawing with
//! what it needs in the same undo step, and the query
//! `drafting_file_blocks` lists the blocks a file offers, a design's per
//! drawing.
//!
//! The work is the drafting crate's (`mitcad_drafting::blocks`), which
//! the command line's Block, Insert, Explode and Edit Block commands use
//! too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::blocks::import::{
    KEPT, SourceDrawing, drawing_named, import_block, insertable, insertable_named, read_block_file,
};
use mitcad_model::drafting::blocks::{
    ATTRIBUTE_CONSTANT, ATTRIBUTE_INVISIBLE, InsertSpec, Originals, attribute_defs, block_named,
    held_blocks,
};
use mitcad_model::drafting::xref::{DesignReader, resolved};
use mitcad_model::drafting::{Drafting, EntityKind, Handle, Tables};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

fn one_count() -> u32 {
    1
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingBlockCommand {
        "drafting_define_block" => Define {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The block's name.
            name: String,
            /// The base point a reference is placed by.
            base: [f64; 2],
            /// The entities of the space it is made of.
            handles: Vec<Handle>,
            /// What becomes of them: `convert` (a reference of the new
            /// block where they were; the default), `keep` or `delete`.
            #[serde(default)]
            originals: Originals,
            #[serde(default)]
            description: Option<String>,
        },
        "drafting_insert_block" => Insert {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The block, by name or handle.
            block: String,
            /// The insertion point.
            at: [f64; 2],
            /// One scale for both directions, or `[x, y]`.
            #[serde(default)]
            scale: Option<Scale>,
            /// Radians, counter-clockwise.
            #[serde(default)]
            rotation: f64,
            #[serde(default = "one_count")]
            columns: u32,
            #[serde(default = "one_count")]
            rows: u32,
            #[serde(default)]
            column_spacing: f64,
            #[serde(default)]
            row_spacing: f64,
            /// Attribute values by tag; those left out take their defaults.
            #[serde(default)]
            values: BTreeMap<String, String>,
            /// Its layer, by name or handle; left out, the current one.
            #[serde(default)]
            layer: Option<String>,
            /// A `.dxf`, `.dwg` or `.mitcad` file the block is taken from
            /// (mitcad#5810), a relative path against `base`: the block,
            /// by its name in the file, is copied into the drawing with
            /// what it needs (merged by name); the drawing's block of that
            /// name is used where it has one.
            #[serde(default)]
            file: Option<String>,
            /// The design's folder, against which a relative `file` is
            /// read.
            #[serde(default)]
            base: Option<String>,
            /// The drawing of a `.mitcad` file the block is in, by id or
            /// name; left out, the one drawing that has a block of that
            /// name.
            #[serde(default)]
            file_drawing: Option<String>,
        },
        "drafting_set_attributes" => SetAttributes {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The block reference.
            handle: Handle,
            /// Attribute values by tag.
            values: BTreeMap<String, String>,
        },
        "drafting_explode" => Explode {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The block references.
            handles: Vec<Handle>,
        },
        "drafting_edit_block" => Edit {
            drawing: String,
            #[serde(default)]
            sheet: Option<usize>,
            /// The reference to open its block through (shown where it
            /// shows it); or `block`.
            #[serde(default)]
            reference: Option<Handle>,
            /// The block by name or handle, opened at its own coordinates.
            #[serde(default)]
            block: Option<String>,
        },
        "drafting_close_block" => Close {
            drawing: String,
            /// Save the changes into the block (the default) or discard
            /// them.
            #[serde(default = "yes")]
            save: bool,
        },
    }
}

fn yes() -> bool {
    true
}

/// A reference's scale: one number for both directions, or two.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Scale {
    Uniform(f64),
    Each([f64; 2]),
}

/// The `drafting_blocks` query: a drawing's blocks.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingBlocksQuery {
    drawing: String,
    /// Also the anonymous blocks (dimensions', hatches' and the like).
    #[serde(default)]
    anonymous: bool,
}

/// What the undo label calls a space.
fn space_name(drawing: &Drawing, sheet: Option<usize>) -> String {
    match sheet.and_then(|si| drawing.sheets.get(si)) {
        Some(s) => format!("the paper space of {}", s.name),
        None => "the model space".to_owned(),
    }
}

/// A layer by name or handle.
fn layer_of(tables: &Tables, text: &str) -> Result<Handle, ApiError> {
    match tables.layers.by_name(text) {
        Some(layer) => Ok(layer.handle),
        None => Handle::parse_hex(text)
            .filter(|h| tables.layers.contains(*h))
            .ok_or_else(|| ApiError(format!("the drawing has no layer {text}"))),
    }
}

/// Runs a block command as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingBlockCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingBlockCommand::Define {
            drawing,
            sheet,
            name,
            base,
            handles,
            originals,
            description,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!("Define the block {name} in {}", old.name);
            let mut changed = old.clone();
            changed.space_mut(sheet).map_err(ApiError)?;
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let (block, reference) = drafting
                .define_block(&id, &name, base, &handles, originals)
                .map_err(ApiError)?;
            if let Some(text) = description
                && let Some(def) = drafting.tables_mut().blocks.get_mut(block)
            {
                def.description = text;
            }
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "block": block, "reference": reference}))
        }
        DraftingBlockCommand::Insert {
            drawing,
            sheet,
            block,
            at,
            scale,
            rotation,
            columns,
            rows,
            column_spacing,
            row_spacing,
            values,
            layer,
            file,
            base,
            file_drawing,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!("Insert the block {block} into {}", space_name(old, sheet));
            // A file's drawings, read before anything changes (mitcad#5810).
            let source = match &file {
                Some(path) => {
                    let drawings = read_file_drawings(path, base.as_deref())?;
                    Some(source_of(&drawings, file_drawing.as_deref(), &block)?)
                }
                None if file_drawing.is_some() => {
                    return Err(ApiError("file_drawing goes with file".to_owned()));
                }
                None => None,
            };
            let mut changed = old.clone();
            changed.space_mut(sheet).map_err(ApiError)?;
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let (handle, kept, unit) = match &source {
                Some(source) => {
                    let imported = import_block(drafting, &id, source, &block).map_err(ApiError)?;
                    (imported.block, imported.kept, imported.scale)
                }
                None => {
                    let handle = block_named(&drafting.tables, &block)
                        .ok_or_else(|| ApiError(format!("the drawing has no block {block}")))?;
                    (handle, false, 1.0)
                }
            };
            let mut spec = InsertSpec::at(handle, at);
            let [sx, sy] = match scale {
                None => [1.0, 1.0],
                Some(Scale::Uniform(s)) => [s, s],
                Some(Scale::Each(s)) => s,
            };
            spec.scale = [sx * unit, sy * unit];
            spec.rotation = rotation;
            spec.columns = columns;
            spec.rows = rows;
            spec.column_spacing = column_spacing;
            spec.row_spacing = row_spacing;
            spec.values = values;
            let mut common = drafting.new_common();
            if let Some(text) = layer {
                common.layer = layer_of(&drafting.tables, &text)?;
            }
            let reference = drafting
                .insert_block(&id, common, &spec)
                .map_err(ApiError)?;
            doc.set_drawing(uid, label, changed)?;
            if source.is_none() {
                return Ok(json!({"drawing": uid, "handle": reference}));
            }
            // A file's block (mitcad#5810): the drawing's block placed, and
            // whether it was the drawing's own of that name.
            Ok(json!({
                "drawing": uid,
                "handle": reference,
                "block": handle,
                "kept": kept,
                "note": kept.then_some(KEPT),
            }))
        }
        DraftingBlockCommand::SetAttributes {
            drawing,
            sheet,
            handle,
            values,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!(
                "Edit the attributes of a block reference in {}",
                space_name(old, sheet)
            );
            let id = old.space_id(sheet).map_err(ApiError)?;
            let mut changed = old.clone();
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            drafting
                .set_attributes(&id, handle, &values)
                .map_err(ApiError)?;
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "handle": handle}))
        }
        DraftingBlockCommand::Explode {
            drawing,
            sheet,
            handles,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!("Explode block references in {}", space_name(old, sheet));
            let id = old.space_id(sheet).map_err(ApiError)?;
            let mut changed = old.clone();
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let made = drafting.explode(&id, &handles).map_err(ApiError)?;
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "handles": made}))
        }
        DraftingBlockCommand::Edit {
            drawing,
            sheet,
            reference,
            block,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            changed.space_mut(sheet).map_err(ApiError)?;
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let by_name = match (&reference, &block) {
                (Some(_), Some(_)) | (None, None) => {
                    return Err(ApiError(
                        "drafting_edit_block takes a reference or a block".to_owned(),
                    ));
                }
                (None, Some(text)) => Some(
                    block_named(&drafting.tables, text)
                        .ok_or_else(|| ApiError(format!("the drawing has no block {text}")))?,
                ),
                (Some(_), None) => None,
            };
            drafting
                .open_block_edit(&id, reference, by_name)
                .map_err(ApiError)?;
            let edit = drafting.block_edit().cloned();
            let name = edit
                .as_ref()
                .and_then(|e| drafting.tables.blocks.get(e.block))
                .map(|b| b.name.clone())
                .unwrap_or_default();
            let label = format!("Edit the block {name} in place");
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "editing": edit}))
        }
        DraftingBlockCommand::Close { drawing, save } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let block = drafting.close_block_edit(save).map_err(ApiError)?;
            let name = drafting
                .tables
                .blocks
                .get(block)
                .map(|b| b.name.clone())
                .unwrap_or_default();
            let label = if save {
                format!("Save the block {name}")
            } else {
                format!("Discard the changes of the block {name}")
            };
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "block": block, "saved": save}))
        }
    }
}

/// Runs the `drafting_blocks` query: each block's `name`, `handle`,
/// `base`, `description`, how many `entities` it has, its `attributes`
/// (tag, prompt, default, invisible, constant) and the `blocks` it holds
/// references of; `editing` the block edited in place, if any.
pub(crate) fn blocks<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingBlocksQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let Some(drafting) = drawing.drafting.get() else {
        return Ok(json!({"drawing": drawing.uid, "blocks": [], "editing": null}));
    };
    let blocks: Vec<Value> = drafting
        .tables
        .blocks
        .iter()
        .filter(|b| query.anonymous || !b.anonymous)
        .map(|b| {
            let attributes: Vec<Value> = b
                .entities
                .iter()
                .filter_map(|e| match &e.kind {
                    EntityKind::AttDef(a) => Some(json!({
                        "tag": a.tag,
                        "prompt": a.prompt,
                        "default": a.text.text,
                        "invisible": a.modes & ATTRIBUTE_INVISIBLE != 0,
                        "constant": a.modes & ATTRIBUTE_CONSTANT != 0,
                    })),
                    _ => None,
                })
                .collect();
            let held: Vec<String> = held_blocks(b)
                .into_iter()
                .filter_map(|h| drafting.tables.blocks.get(h).map(|d| d.name.clone()))
                .collect();
            json!({
                "name": b.name,
                "handle": b.handle,
                "base": b.base,
                "description": b.description,
                "entities": b.entities.len(),
                "attributes": attributes,
                "values": attribute_defs(b).len(),
                "blocks": held,
                "xref": !b.xref_path.is_empty(),
                // Offered by Insert's chooser (mitcad#5810): neither
                // anonymous nor an external reference's.
                "insertable": insertable(b),
            })
        })
        .collect();
    let editing = drafting.block_edit().map(|e| {
        json!({
            "block": e.block,
            "name": drafting.tables.blocks.get(e.block).map(|b| b.name.clone()),
            "reference": e.reference,
            "working": e.working.len(),
            // An external reference edited in place (mitcad#5215): its path.
            "xref": e.xref.as_ref().map(|x| x.path.clone()),
        })
    });
    Ok(json!({"drawing": drawing.uid, "blocks": blocks, "editing": editing}))
}

// --- Blocks of a file (mitcad#5810) -----------------------------------------------

/// The `drafting_file_blocks` query: the blocks Insert can take from a
/// `.dxf`, `.dwg` or `.mitcad` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingFileBlocksQuery {
    /// The file; a relative path is against `base`.
    file: String,
    /// The design's folder.
    #[serde(default)]
    base: Option<String>,
}

/// The model's reader of a design file's drawings, for the command line's
/// Insert (mitcad#5810): one reader held, so that the command line's
/// files given with each input stay equal.
pub(crate) fn design_reader() -> DesignReader {
    static READER: OnceLock<DesignReader> = OnceLock::new();
    READER
        .get_or_init(|| {
            DesignReader(Arc::new(|file: &Path| {
                mitcad_model::file::read_design_drawings(file).map_err(|e| e.to_string())
            }))
        })
        .clone()
}

/// The file a path names: a relative one against the design's folder.
fn file_path(path: &str, base: Option<&str>) -> PathBuf {
    let folder = base
        .filter(|b| !b.trim().is_empty())
        .map(|b| std::path::absolute(b.trim()).unwrap_or_else(|_| PathBuf::from(b.trim())));
    let file = resolved(path.trim(), folder.as_deref());
    std::path::absolute(&file).unwrap_or(file)
}

/// A file's drawings whose blocks can be inserted.
fn read_file_drawings(path: &str, base: Option<&str>) -> Result<Vec<SourceDrawing>, ApiError> {
    read_block_file(&file_path(path, base), Some(&design_reader())).map_err(ApiError)
}

/// The drawing of a file a block is taken from: the one named, or the one
/// drawing that has an insertable block of that name.
fn source_of(
    drawings: &[SourceDrawing],
    named: Option<&str>,
    block: &str,
) -> Result<Arc<Drafting>, ApiError> {
    let holds = |d: &SourceDrawing| {
        d.drafting
            .as_deref()
            .is_some_and(|s| insertable_named(s, block).is_some())
    };
    if let Some(text) = named {
        let drawing = drawing_named(drawings, text)
            .ok_or_else(|| ApiError(format!("the file has no drawing {text}")))?;
        if !holds(drawing) {
            return Err(ApiError(format!(
                "the drawing {} of the file has no block {block}",
                drawing.name
            )));
        }
        return Ok(drawing.drafting.clone().expect("it holds the block"));
    }
    let holding: Vec<&SourceDrawing> = drawings.iter().filter(|d| holds(d)).collect();
    match holding.as_slice() {
        [] => Err(ApiError(format!("the file has no block {block}"))),
        [one] => Ok(one.drafting.clone().expect("it holds the block")),
        several => {
            let names: Vec<&str> = several.iter().map(|d| d.name.as_str()).collect();
            Err(ApiError(format!(
                "the drawings {} of the file each have a block {block}: give file_drawing",
                names.join(", ")
            )))
        }
    }
}

/// Runs the `drafting_file_blocks` query: the file (`file`, absolute),
/// whether it is a design (`design`), and its `drawings` (a DXF or DWG
/// file's one, named after the file, `id` null; a design's each, by `id`
/// and `name`), each with its insertable `blocks` by name: `name`,
/// `description`, `entities`, `attributes` (how many values a reference
/// asks for) and `blocks` (the names of the blocks it holds).
pub(crate) fn file_blocks(query: &DraftingFileBlocksQuery) -> Result<Value, ApiError> {
    let file = file_path(&query.file, query.base.as_deref());
    let drawings = read_block_file(&file, Some(&design_reader())).map_err(ApiError)?;
    let design = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mitcad"));
    let listed: Vec<Value> = drawings
        .iter()
        .map(|d| {
            let blocks: Vec<Value> = d
                .blocks()
                .into_iter()
                .map(|b| {
                    let held: Vec<String> = d
                        .drafting
                        .as_deref()
                        .map(|s| {
                            held_blocks(b)
                                .into_iter()
                                .filter_map(|h| s.tables.blocks.get(h).map(|x| x.name.clone()))
                                .collect()
                        })
                        .unwrap_or_default();
                    json!({
                        "name": b.name,
                        "description": b.description,
                        "entities": b.entities.len(),
                        "attributes": attribute_defs(b).len(),
                        "blocks": held,
                    })
                })
                .collect();
            json!({
                "id": (!d.id.is_empty()).then_some(d.id.as_str()),
                "name": d.name,
                "blocks": blocks,
            })
        })
        .collect();
    Ok(json!({
        "file": file.display().to_string(),
        "design": design,
        "drawings": listed,
    }))
}
