// SPDX-License-Identifier: MIT
//! Blocks of another drawing file (mitcad#5810): Insert's block chosen
//! from a `.dxf`, `.dwg` or MitCad design file, copied into the drawing
//! and placed.
//!
//! - [`insertable`]: the blocks a person chooses from, in a drawing or a
//!   file: named, neither anonymous (a dimension's, a hatch's) nor an
//!   external reference, nor one an external reference brought
//!   (`<reference>|<name>`).
//! - [`import_block`] copies a file's block into the drawing with the
//!   blocks it holds and the layers, line types and styles they use,
//!   merged by name as XREF Bind's Insert mode merges an attached
//!   drawing (`crate::xref::bind`): an entry the drawing has of a name
//!   is the drawing's, a missing one is copied. The copy goes through the
//!   drafting clipboard (mitcad#4750), a reference of the block copied
//!   from the file's drawing and pasted into a space of its own, which is
//!   then dropped: the definitions stay, nothing stays linked to the file
//!   and the file's drawing is not changed.
//! - A block whose name the drawing has already is the drawing's own:
//!   [`Imported::kept`], nothing copied.
//! - A block that holds an external reference is refused in words: the
//!   reference's drawing is attached instead (XATTACH).
//!
//! The files are read by the caller: a DXF or DWG file by
//! [`crate::xref::read_drawing`], a design's drawings by the model
//! ([`crate::xref::DesignReader`]), so that the drafting crate reads no
//! design file.

use std::path::Path;
use std::sync::Arc;

use crate::clipboard;
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::BlockDef;
use crate::xref::{DesignReader, SEPARATOR, is_xref, read_drawing};

use super::InsertSpec;

/// A drawing of a file whose blocks can be inserted: a DXF or DWG file's
/// one drawing, or one of a design's drawings.
#[derive(Clone, Debug)]
pub struct SourceDrawing {
    /// The design's drawing id (`D1`); empty for a DXF or DWG file.
    pub id: String,
    /// The drawing's name; a DXF or DWG file's name without its extension.
    pub name: String,
    /// Its 2D drafting; None for a design's drawing with none (or whose
    /// drafting could not be read).
    pub drafting: Option<Arc<Drafting>>,
}

impl SourceDrawing {
    /// Its insertable blocks ([`insertable_blocks`]); none without
    /// drafting.
    pub fn blocks(&self) -> Vec<&BlockDef> {
        self.drafting
            .as_deref()
            .map(insertable_blocks)
            .unwrap_or_default()
    }
}

/// Whether a path names a design file by its extension (`.mitcad`).
fn is_design(file: &Path) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mitcad"))
}

/// Whether a file is one whose blocks Insert reads: a `.dxf`, `.dwg` or
/// `.mitcad` file that is there.
pub fn is_block_file(file: &Path) -> bool {
    file.is_file() && (is_design(file) || is_drawing_ext(file))
}

fn is_drawing_ext(file: &Path) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dxf") || e.eq_ignore_ascii_case("dwg"))
}

/// Whether a typed text looks like a file Insert reads (its extension),
/// there or not.
pub fn names_block_file(text: &str) -> bool {
    let path = Path::new(text.trim());
    is_design(path) || is_drawing_ext(path)
}

/// The drawings of a file whose blocks can be inserted: a DXF or DWG
/// file's one drawing (named after the file), each drawing of a MitCad
/// design (read by `designs`, the model's). Refused in words for a file
/// that is not there or not read, and for a design where none reads it.
pub fn read_block_file(
    file: &Path,
    designs: Option<&DesignReader>,
) -> Result<Vec<SourceDrawing>, String> {
    if !is_block_file(file) {
        return Err("The file is no .dxf, .dwg or .mitcad file that is there.".to_string());
    }
    if is_design(file) {
        let reader = designs.ok_or_else(|| {
            "MitCad designs are read for their blocks only in the app.".to_string()
        })?;
        return reader.read(file);
    }
    let (drafting, _) = read_drawing(file)?;
    let name = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(vec![SourceDrawing {
        id: String::new(),
        name,
        drafting: Some(Arc::new(drafting)),
    }])
}

/// The drawing of a file's drawings that a text names: by its id (`D1`)
/// or name, any case. None for a text naming none.
pub fn drawing_named<'a>(drawings: &'a [SourceDrawing], text: &str) -> Option<&'a SourceDrawing> {
    let text = text.trim();
    drawings
        .iter()
        .find(|d| !d.id.is_empty() && d.id.eq_ignore_ascii_case(text))
        .or_else(|| {
            let lower = text.to_lowercase();
            drawings
                .iter()
                .find(|d| d.name.trim().to_lowercase() == lower)
        })
}

/// The drawings of a file holding insertable blocks.
pub fn with_blocks(drawings: &[SourceDrawing]) -> Vec<&SourceDrawing> {
    drawings.iter().filter(|d| !d.blocks().is_empty()).collect()
}

/// Whether a block is one a person inserts: named, neither anonymous nor
/// an external reference, nor one an external reference brought.
pub fn insertable(block: &BlockDef) -> bool {
    !block.anonymous
        && !is_xref(block)
        && !block.name.trim().is_empty()
        && !block.name.starts_with('*')
        && !block.name.contains(SEPARATOR)
}

/// A drawing's insertable blocks, by name without case.
pub fn insertable_blocks(d: &Drafting) -> Vec<&BlockDef> {
    let mut blocks: Vec<&BlockDef> = d.tables.blocks.iter().filter(|b| insertable(b)).collect();
    blocks.sort_by_key(|b| b.name.to_lowercase());
    blocks
}

/// An insertable block of a drawing by name (any case, spaces around it
/// left out).
pub fn insertable_named<'a>(d: &'a Drafting, name: &str) -> Option<&'a BlockDef> {
    d.tables
        .blocks
        .by_name(name.trim())
        .filter(|b| insertable(b))
}

/// The scale that keeps a file's block its size in a space of the
/// drawing: the file's unit over the space's (a sheet's paper space is
/// millimetres); 1 when either is unitless.
pub fn unit_scale(source: &Drafting, d: &Drafting, space: &SpaceId) -> f64 {
    let to = match space {
        SpaceId::Model => d.units().mm_per_unit(),
        SpaceId::Paper(_) => Some(1.0),
    };
    match (source.units().mm_per_unit(), to) {
        (Some(from), Some(to)) if from > 0.0 && to > 0.0 => from / to,
        _ => 1.0,
    }
}

/// What [`import_block`] did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imported {
    /// The drawing's block to place.
    pub block: Handle,
    /// Whether the drawing had a block of that name, which is used as it
    /// is (nothing copied).
    pub kept: bool,
    /// The scale that keeps the block its size in the space
    /// ([`unit_scale`]); 1 for a block kept.
    pub scale: f64,
}

/// What a person is told when the drawing's own block of a file block's
/// name is placed.
pub const KEPT: &str = "The drawing has a block of that name already: its own block is placed.";

/// A free key for a space of the drawing's own while copying.
pub(crate) fn free_paper(d: &Drafting, stem: &str) -> String {
    (0..)
        .map(|n| format!("*{stem}{n}"))
        .find(|k| !d.papers.contains_key(k))
        .expect("the numbers go on")
}

/// Copies the block `name` of `source` (a file's drawing) into `d` for a
/// reference in `space`: the blocks it holds and the table entries they
/// use come along, merged by name (the drawing's entry of a name used).
/// A block whose name `d` has is `d`'s own ([`Imported::kept`]). Refused
/// in words for a name `source` has no insertable block of, and for a
/// block holding an external reference. `source` is not changed.
pub fn import_block(
    d: &mut Drafting,
    space: &SpaceId,
    source: &Drafting,
    name: &str,
) -> Result<Imported, String> {
    let def = insertable_named(source, name)
        .ok_or_else(|| "The file has no block of that name.".to_string())?;
    if let Some(own) = d.tables.blocks.by_name(&def.name) {
        return Ok(Imported {
            block: own.handle,
            kept: true,
            scale: 1.0,
        });
    }
    let block_name = def.name.clone();
    let block = def.handle;
    // A reference of the block in a space of the copy's own, copied with
    // what it needs as the clipboard copies a selection.
    let mut from = source.clone();
    let key = free_paper(&from, "INSERT");
    from.papers.insert(key.clone(), Store::new());
    let common = from.new_common();
    let reference = from.insert_block(
        &SpaceId::Paper(key.clone()),
        common,
        &InsertSpec::at(block, [0.0, 0.0]),
    )?;
    let clip = clipboard::copy(&from, &SpaceId::Paper(key), &[reference], [0.0, 0.0])?;
    if clip.blocks.iter().any(|b| is_xref(&b.block)) {
        return Err(
            "The block holds an external reference: attach its drawing instead.".to_string(),
        );
    }
    // Pasted into a space of the drawing's own, then dropped with the
    // reference: the definitions stay.
    let key = free_paper(d, "INSERT");
    d.papers.insert(key.clone(), Store::new());
    let pasted = clipboard::paste(d, &SpaceId::Paper(key.clone()), &clip, [0.0, 0.0]);
    d.papers.remove(&key);
    pasted?;
    let copied = d
        .tables
        .blocks
        .by_name(&block_name)
        .map(|b| b.handle)
        .ok_or_else(|| "The block could not be copied.".to_string())?;
    Ok(Imported {
        block: copied,
        kept: false,
        scale: unit_scale(source, d, space),
    })
}

#[cfg(test)]
mod tests;
