// SPDX-License-Identifier: MIT
//! Open Reference and external references edited in place (mitcad#5215).
//!
//! - **Open Reference** ([`reference_file`]): the file of a reference
//!   picked (a nested one's own file), resolved as [`super::resolved`]
//!   does, for the app to open in its own tab; refused in words when it is
//!   not found or is no drawing file.
//! - **Edit Reference** ([`open_edit`]): the reference opens for editing
//!   where it shows, as Edit Block opens a block (the reference hidden,
//!   its block's entities copied into the space as the working set,
//!   [`crate::blocks::BlockEdit`] with its [`XrefEdit`]); a nested
//!   reference is reached through the references holding it
//!   ([`references_at`]). Refused in words before anything opens: the file
//!   not found, read-only, its folder not writable, changed on disk since
//!   the reference was loaded, open in a tab of the app with changes not
//!   saved, of a format or version MitCad does not write, or a `.dwg`
//!   holding 2D content the DWG writer leaves out ([`check_dwg_whole`]
//!   writes it as Save would and says what would be lost, mitcad#5313), or
//!   a `.dxf` holding regions MitCad could not read
//!   and cannot write back (`check_dxf_whole`, mitcad#6171).
//! - **Locked drawing:** while it is open, every entity of the drawing that
//!   is not part of the working set is drawn faded and snapped to, but
//!   cannot be selected ([`crate::select::selectable`]), and a step that
//!   changed or erased one is refused ([`locked_changed`]: the command
//!   line and every edit of a drawing through the model check it);
//!   attaching, reloading, binding and detaching references, Edit Block
//!   and Purge are refused until Close Reference.
//! - **Close Reference** ([`close_edit`]): *Save* maps the working set
//!   back into the referenced drawing's coordinates (the reference's
//!   placement, then its unit scale), names its dependent entries as the
//!   file does (`<reference>|Walls` to `Walls`), and puts it into the
//!   drawing read from the file again: an entity not changed stays as the
//!   file has it, a changed one keeps its handle, a new one is added, an
//!   erased one goes; a layer or style of this drawing a new entity uses
//!   is added to the file under its own name. The file is written in its
//!   own format and version, the rest of it (layouts, paper spaces,
//!   objects, header) as read, its previous content kept beside it as
//!   `<name>.bak`; then every reference of that file in the drawing is
//!   loaded again from it. A `.dwg` is made before anything is written:
//!   when its writer leaves anything out after all (a region without a
//!   shape the edit drew), Save is refused in words, nothing written and the
//!   edit left open. The 3D bodies of a mixed `.dwg` go back into it as they
//!   were stored; where one cannot, Save asks before it leaves it out
//!   ([`close_edit_or_ask`], [`NotSaved::AsksAboutBodies`], mitcad#6601).
//!   *Discard* writes nothing.
//!
//! The file's handles of the working copies are found when the edit opens
//! ([`XrefEdit::origins`]): the reference's block holds the file's model
//! space entities in its draw order, as the clipboard copied them when it
//! was loaded, so the drawing read again and copied the same way pairs
//! them one to one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mitcad_dwg::bodies::Bodies;
use mitcad_geom2d::geometry::P2;
use mitcad_model_base::Sha256;
use serde::{Deserialize, Serialize};

use super::{SEPARATOR, XrefFiles, depends_on};
use super::{each_name, file_key, is_drawing_file, is_xref, read_drawing, read_reference, reload};
use crate::blocks::{Placement, place_common, place_kind};
use crate::clipboard;
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;

/// Why a command waits for Close Reference.
pub const CLOSE_FIRST: &str =
    "An external reference is being edited in place: close it with Close Reference first.";

/// Why an entity of the drawing round an edited reference cannot change.
pub const LOCKED: &str = "The drawing is locked while an external reference is edited in place: \
     only the reference's entities can be selected and changed until Close Reference.";

/// Why Save cannot write here.
const NO_FILES: &str =
    "Saving a reference back writes its drawing file, which this command line cannot do here.";

/// An external reference edited in place: what Close Reference needs to
/// write it back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct XrefEdit {
    /// The reference's name, as the drawing shows it.
    pub name: String,
    /// Its path as the drawing stores it, as the user knows it.
    pub path: String,
    /// Its file, absolute, as resolved when the edit opened.
    pub file: String,
    /// What the file held when the edit opened ([`file_stamp`]).
    pub stamp: String,
    /// The file's handles of the working copies, in the order of
    /// [`crate::blocks::BlockEdit::working`]; empty when they could not be
    /// paired (every entity is then written with a new handle).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origins: Vec<Handle>,
}

/// What a file holds, as a stamp: the SHA-256 of its bytes; empty when it
/// cannot be read.
pub fn file_stamp(file: &Path) -> String {
    std::fs::read(file)
        .map(|bytes| Sha256::of(&bytes).to_string())
        .unwrap_or_default()
}

/// Gives an external reference's block the stamp of the file it was
/// loaded from.
pub fn set_stamp(d: &mut Drafting, block: Handle, stamp: &str) {
    let same = d
        .tables
        .blocks
        .get(block)
        .is_none_or(|b| b.xref_stamp == stamp);
    if same {
        return;
    }
    if let Some(def) = d.tables_mut().blocks.get_mut(block) {
        def.xref_stamp = stamp.to_string();
    }
}

// --- Picking ---------------------------------------------------------------------

/// The map of the block a chain of references shows into the space: the
/// first a reference of the space, each next one an entity of the block
/// of the one before; with that block.
pub fn chain_placement(
    d: &Drafting,
    space: &SpaceId,
    chain: &[Handle],
) -> Result<(Handle, Placement), String> {
    let store = d
        .space(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let (first, rest) = chain
        .split_first()
        .ok_or_else(|| "Select an external reference.".to_string())?;
    let e = store
        .get(*first)
        .ok_or_else(|| "The reference is not in this space.".to_string())?;
    let mut placed = insert_placement(d, e)?;
    for h in rest {
        let def =
            d.tables.blocks.get(placed.0).ok_or_else(|| {
                "The reference names a block the drawing does not have.".to_string()
            })?;
        let inner = def
            .entities
            .get(*h)
            .ok_or_else(|| "The nested reference is not in its reference.".to_string())?;
        let (block, map) = insert_placement(d, inner)?;
        placed = (block, map.then(&placed.1));
    }
    Ok(placed)
}

/// A block reference's block and the map of its block into where it is.
fn insert_placement(d: &Drafting, e: &Entity) -> Result<(Handle, Placement), String> {
    let EntityKind::Insert(insert) = &e.kind else {
        return Err("Select an external reference.".to_string());
    };
    let def = d
        .tables
        .blocks
        .get(insert.block)
        .ok_or_else(|| "The reference names a block the drawing does not have.".to_string())?;
    Ok((insert.block, Placement::of_insert(insert, def.base, 0, 0)))
}

/// The external references a point of a space is on: the chain of the
/// space's block reference under it, then each nested reference under the
/// point within the one before, outermost first; only the chains that end
/// at an external reference. Empty where no reference is.
pub fn references_at(d: &Drafting, space: &SpaceId, at: P2) -> Vec<Vec<Handle>> {
    let Some(store) = d.space(space) else {
        return Vec::new();
    };
    let Some(first) = crate::blocks::reference_at(store, at) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut chain = vec![first];
    // Deep enough for any drawing; a block never holds itself.
    for _ in 0..32 {
        let Ok((block, map)) = chain_placement(d, space, &chain) else {
            break;
        };
        let Some(def) = d.tables.blocks.get(block) else {
            break;
        };
        if is_xref(def) {
            out.push(chain.clone());
        }
        let Some(local) = map.inverse().map(|m| m.apply(at)) else {
            break;
        };
        match crate::blocks::reference_at(&def.entities, local) {
            Some(inner) => chain.push(inner),
            None => break,
        }
    }
    out
}

/// The name of the block a chain of references shows.
pub fn chain_name(d: &Drafting, space: &SpaceId, chain: &[Handle]) -> Option<String> {
    let (block, _) = chain_placement(d, space, chain).ok()?;
    d.tables.blocks.get(block).map(|b| b.name.clone())
}

// --- Open Reference ----------------------------------------------------------------

/// Open Reference: the file of the external reference a chain of
/// references shows (a nested one's own), absolute; refused in words when
/// it is not found or is no drawing file.
pub fn reference_file(
    d: &Drafting,
    space: &SpaceId,
    chain: &[Handle],
    files: &XrefFiles,
) -> Result<PathBuf, String> {
    let (block, _) = chain_placement(d, space, chain)?;
    file_of_block(d, block, files)
}

/// The file of an external reference's block, refused in words when it is
/// not found or is no drawing file.
pub fn file_of_block(d: &Drafting, block: Handle, files: &XrefFiles) -> Result<PathBuf, String> {
    let def = d
        .tables
        .blocks
        .get(block)
        .ok_or_else(|| "The drawing has no such block.".to_string())?;
    if !is_xref(def) {
        return Err(format!(
            "{} is a block of the drawing, not an external reference.",
            def.name
        ));
    }
    let file = files.file(&def.xref_path);
    if !file.is_file() {
        return Err(format!(
            "The drawing file of {}, {}, is not found.",
            def.name, def.xref_path
        ));
    }
    if !is_drawing_file(&file) {
        return Err(format!(
            "The file of {}, {}, is no .dxf or .dwg drawing.",
            def.name, def.xref_path
        ));
    }
    Ok(file)
}

// --- Edit Reference ----------------------------------------------------------------

/// The formats written back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Dxf,
    Dwg,
}

/// A referenced file checked for writing back: its format and the drawing
/// as read from it (its nested references not loaded), with the 3D
/// entities of a `.dwg` as it stores them.
struct Writable {
    format: Format,
    drawing: Drafting,
    bodies: Bodies,
}

/// Checks that a reference's file can be written back, refused in words
/// naming the reference and its path as stored: not found, of a format or
/// version not written, read-only, its folder not writable, open in the
/// app with changes not saved, unreadable.
fn check_writable(
    name: &str,
    path: &str,
    file: &Path,
    files: &XrefFiles,
) -> Result<Writable, String> {
    if !file.is_file() {
        return Err(format!(
            "“{name}” cannot be edited in place: its drawing file {path} is not found."
        ));
    }
    let extension = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let format = match extension.as_str() {
        "dxf" => Format::Dxf,
        "dwg" => Format::Dwg,
        _ => {
            return Err(format!(
                "“{name}” cannot be edited in place: MitCad writes back .dxf and .dwg drawings \
                 only, and {path} is neither."
            ));
        }
    };
    let read_only = std::fs::metadata(file).is_ok_and(|m| m.permissions().readonly())
        || std::fs::OpenOptions::new().append(true).open(file).is_err();
    if read_only {
        return Err(format!(
            "“{name}” cannot be edited in place: its drawing file {path} is read-only."
        ));
    }
    let folder = file.parent().unwrap_or(Path::new("."));
    if std::fs::metadata(folder).is_ok_and(|m| m.permissions().readonly()) {
        return Err(format!(
            "“{name}” cannot be edited in place: the folder of its drawing file {path} cannot be \
             written."
        ));
    }
    let key = file_key(file);
    if files.unsaved.iter().any(|f| file_key(f) == key) {
        return Err(format!(
            "“{name}” cannot be edited in place: its drawing file {path} is open in another tab \
             with changes not saved. Save or close it there first."
        ));
    }
    let read = match format {
        Format::Dxf => read_drawing(file).map(|(drawing, _)| (drawing, Bodies::default())),
        Format::Dwg => std::fs::read(file)
            .map_err(|e| e.to_string())
            .and_then(|bytes| crate::dwg::read_with_bodies(&bytes))
            .map(|(read, bodies)| (read.dxf.drafting, bodies)),
    };
    let (drawing, bodies) = read.map_err(|_| {
        format!("“{name}” cannot be edited in place: its drawing file {path} cannot be read.")
    })?;
    if format == Format::Dwg {
        let written = crate::dwg::own_version(&drawing)
            .is_some_and(|v| mitcad_dwg::from_dxf::VERSIONS.contains(&v));
        if !written {
            return Err(format!(
                "“{name}” cannot be edited in place: MitCad does not write drawings of the version \
                 of {path} back."
            ));
        }
    }
    Ok(Writable {
        format,
        drawing,
        bodies,
    })
}

/// Checks that the DWG writer writes a `.dwg` reference's drawing whole
/// (mitcad#5313): the drawing as read is written as Save would write it
/// (its own version) and refused in words, naming the reference, its path
/// as stored and what would be lost, when the writer leaves anything out.
/// A 3D body that cannot go back is no refusal: Save asks about it.
fn check_dwg_whole(name: &str, path: &str, writable: &Writable) -> Result<(), String> {
    if writable.format != Format::Dwg {
        return Ok(());
    }
    let written = crate::dwg::write_with_bodies(
        &writable.drawing,
        &crate::dxf::WriteOptions::default(),
        None,
        &writable.bodies,
    )
    .map_err(|_| {
        format!(
            "“{name}” cannot be edited in place: its drawing file {path} cannot be written back."
        )
    })?;
    if written.left_out.is_empty() {
        return Ok(());
    }
    Err(format!(
        "“{name}” cannot be edited in place: its drawing file {path} holds {}, which MitCad's DWG \
         writer leaves out, so saving it back would lose them.",
        left_out_in_words(&written.left_out)
    ))
}

/// Checks that a `.dxf` reference's drawing is written back whole
/// (mitcad#6171): the DXF writer leaves out only regions in the file's own
/// version, those whose body MitCad could not read and the file keeps where
/// its version does not ([`crate::dxf::regions_left_out`]). Refused in words.
fn check_dxf_whole(name: &str, path: &str, writable: &Writable) -> Result<(), String> {
    if writable.format != Format::Dxf {
        return Ok(());
    }
    let d = &writable.drawing;
    let version = crate::dxf::written_version(d, &crate::dxf::WriteOptions::default());
    let regions = match crate::dxf::regions_left_out(d, &version).regions_left_out() {
        0 => return Ok(()),
        1 => "1 region".to_string(),
        n => format!("{n} regions"),
    };
    Err(format!(
        "“{name}” cannot be edited in place: its drawing file {path} holds {regions} that could \
         not be read, which saving it back would lose."
    ))
}

/// The bytes of a `.dwg` file Save writes, refused in words (the file not
/// written) when the writer left anything out after all (mitcad#5313): a
/// kind the edit added that the writer has no form for.
fn dwg_bytes_whole(
    name: &str,
    path: &str,
    written: crate::dwg::DwgWritten,
) -> Result<Vec<u8>, String> {
    if written.left_out.is_empty() {
        return Ok(written.bytes);
    }
    Err(format!(
        "{name} was not saved: writing its drawing file {path} back would leave out {}, which \
         MitCad's DWG writer has no form for. Nothing was written; erase them from the edit or \
         discard it.",
        left_out_in_words(&written.left_out)
    ))
}

/// What the DWG writer left out, in words: each kind with its count
/// (`2 multileaders, 1 multileader style`), kinds of the same name
/// together, the kinds not named here counted together as other items; no
/// type names or handles.
fn left_out_in_words(left: &std::collections::BTreeMap<String, usize>) -> String {
    let words = |kind: &str| -> Option<(&'static str, &'static str)> {
        Some(match kind {
            "MULTILEADER" => ("multileader", "multileaders"),
            "MLEADERSTYLE" => ("multileader style", "multileader styles"),
            "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS" => (
                "annotation scale of a multileader",
                "annotation scales of multileaders",
            ),
            "ACAD_TABLE" => ("table", "tables"),
            "TABLESTYLE" => ("table style", "table styles"),
            "REGION" => ("region", "regions"),
            "FIELD" => ("field", "fields"),
            "FIELDLIST" => ("field list", "field lists"),
            "ARC_DIMENSION" => ("arc length dimension", "arc length dimensions"),
            "DIMENSION" => ("dimension", "dimensions"),
            "SCALE" => ("annotation scale", "annotation scales"),
            "SPATIAL_FILTER" => ("clip boundary", "clip boundaries"),
            "XRECORD" => ("extended data record", "extended data records"),
            "BLOCK" => ("block", "blocks"),
            "PDFUNDERLAY" => ("PDF underlay", "PDF underlays"),
            // The 3D entities (mitcad#6601).
            "3DSOLID" => ("3D solid", "3D solids"),
            "BODY" => ("3D body", "3D bodies"),
            "3DFACE" => ("3D face", "3D faces"),
            "MESH" | mitcad_dwg::bodies::MESH => ("mesh", "meshes"),
            mitcad_dwg::bodies::UNREADABLE => (
                "object that could not be read",
                "objects that could not be read",
            ),
            kind if mitcad_dwg::objects::SURFACE_CLASSES.contains(&kind) => ("surface", "surfaces"),
            _ => return None,
        })
    };
    let count = |n: usize, (one, many): (&str, &str)| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    let mut named: std::collections::BTreeMap<(&str, &str), usize> = Default::default();
    let mut other = 0;
    for (kind, n) in left {
        match words(kind) {
            Some(w) => *named.entry(w).or_default() += n,
            None => other += n,
        }
    }
    let mut parts: Vec<(usize, String)> =
        named.into_iter().map(|(w, n)| (n, count(n, w))).collect();
    // The most first, then by name; the kinds not named last.
    parts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut out: Vec<String> = parts.into_iter().map(|(_, s)| s).collect();
    if other > 0 {
        out.push(count(
            other,
            ("item of another kind", "items of other kinds"),
        ));
    }
    out.join(", ")
}

/// Why a file changed on disk is refused.
fn changed_on_disk(name: &str, path: &str) -> String {
    format!(
        "“{name}” cannot be edited in place: its drawing file {path} changed since the reference \
         was loaded. Reload it first."
    )
}

/// The file's handles of a reference's block entities, in their order:
/// the drawing read for the reference copied as loading copied it; None
/// when they do not pair one to one.
fn origins(block: &crate::tables::BlockDef, file: &Path) -> Option<Vec<Handle>> {
    let read = read_reference(file).ok()?;
    let source = &read.drafting;
    let clip =
        clipboard::copy(source, &SpaceId::Model, &source.model.handles(), [0.0, 0.0]).ok()?;
    if clip.entities.len() != block.entities.len() {
        return None;
    }
    let paired = clip
        .entities
        .iter()
        .zip(block.entities.iter())
        .all(|(a, b)| std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind));
    paired.then(|| clip.entities.iter().map(|e| e.handle).collect())
}

/// Edit Reference: opens the external reference a chain of references
/// shows ([`references_at`]: the space's reference first, then the nested
/// ones) for editing where it shows, its file checked first
/// ([`check_writable`], refused in words) and its handles paired.
pub fn open_edit(
    d: &mut Drafting,
    space: &SpaceId,
    chain: &[Handle],
    files: &XrefFiles,
) -> Result<(), String> {
    if let Some(edit) = d.block_edit() {
        return Err(if edit.xref.is_some() {
            CLOSE_FIRST.to_string()
        } else {
            "A block is being edited in place: close it with Close Block first.".to_string()
        });
    }
    let (block, placement) = chain_placement(d, space, chain)?;
    let def = d
        .tables
        .blocks
        .get(block)
        .ok_or_else(|| "The drawing has no such block.".to_string())?;
    if !is_xref(def) {
        return Err(format!(
            "{} is a block of the drawing, not an external reference: edit it with Edit Block.",
            def.name
        ));
    }
    let name = def.name.clone();
    let path = def.xref_path.clone();
    let file = files.file(&path);
    let writable = check_writable(&name, &path, &file, files)?;
    check_dwg_whole(&name, &path, &writable)?;
    check_dxf_whole(&name, &path, &writable)?;
    let stamp = file_stamp(&file);
    if !def.xref_stamp.is_empty() && def.xref_stamp != stamp {
        return Err(changed_on_disk(&name, &path));
    }
    // The file's content pairs with what the reference shows (also for a
    // reference loaded before stamps were kept).
    let origins = if def.entities.is_empty() {
        Vec::new()
    } else {
        origins(def, &file).ok_or_else(|| changed_on_disk(&name, &path))?
    };
    d.open_edit_at(space, block, placement, chain.first().copied())?;
    if let Some(edit) = d.tables_mut().block_edit.as_mut() {
        edit.xref = Some(XrefEdit {
            name,
            path,
            file: file.to_string_lossy().into_owned(),
            stamp,
            origins,
        });
    }
    Ok(())
}

/// Edit Reference where no file may be read (an external client's): the
/// reference opens as [`open_edit`] opens it, its file not checked and its
/// handles paired only when Save, which reads and writes the file, runs
/// where files may be written ([`close_edit`]).
pub fn open_edit_unchecked(
    d: &mut Drafting,
    space: &SpaceId,
    chain: &[Handle],
) -> Result<(), String> {
    if let Some(edit) = d.block_edit() {
        return Err(if edit.xref.is_some() {
            CLOSE_FIRST.to_string()
        } else {
            "A block is being edited in place: close it with Close Block first.".to_string()
        });
    }
    let (block, placement) = chain_placement(d, space, chain)?;
    let def = d
        .tables
        .blocks
        .get(block)
        .ok_or_else(|| "The drawing has no such block.".to_string())?;
    if !is_xref(def) {
        return Err(format!(
            "{} is a block of the drawing, not an external reference: edit it with Edit Block.",
            def.name
        ));
    }
    let xref = XrefEdit {
        name: def.name.clone(),
        path: def.xref_path.clone(),
        file: String::new(),
        stamp: def.xref_stamp.clone(),
        origins: Vec::new(),
    };
    d.open_edit_at(space, block, placement, chain.first().copied())?;
    if let Some(edit) = d.tables_mut().block_edit.as_mut() {
        edit.xref = Some(xref);
    }
    Ok(())
}

/// What Close Reference's Save wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Saved {
    /// The reference's name.
    pub name: String,
    /// The file written, absolute.
    pub file: PathBuf,
    /// The file's previous content, beside it.
    pub backup: PathBuf,
    /// Entities changed, added and erased in the file.
    pub changed: usize,
    pub added: usize,
    pub erased: usize,
    /// References of the file loaded again from it.
    pub reloaded: usize,
    /// 3D bodies of the file left out of it, as they could not go back
    /// unchanged and the person said to save without them (mitcad#6601).
    #[serde(skip_serializing_if = "is_zero")]
    pub bodies_left_out: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Why Save did not write; the edit stays open and nothing is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotSaved {
    /// It cannot, in words.
    Refused(String),
    /// 3D bodies of the file cannot go back into it unchanged: which, in
    /// words. Save writes the file without them only when told to
    /// ([`close_edit_or_ask`]'s `leave_out_bodies`).
    AsksAboutBodies(String),
}

impl NotSaved {
    /// The reason in words.
    pub fn into_words(self) -> String {
        match self {
            NotSaved::Refused(why) | NotSaved::AsksAboutBodies(why) => why,
        }
    }
}

impl From<String> for NotSaved {
    fn from(why: String) -> NotSaved {
        NotSaved::Refused(why)
    }
}

/// The reference edited in place, refused in words when none is.
fn xref_edit(d: &Drafting) -> Result<(crate::blocks::BlockEdit, XrefEdit), String> {
    let edit = d
        .block_edit()
        .filter(|e| e.xref.is_some())
        .cloned()
        .ok_or_else(|| "No external reference is being edited in place.".to_string())?;
    let xref = edit.xref.clone().unwrap_or_else(|| XrefEdit {
        name: String::new(),
        path: String::new(),
        file: String::new(),
        stamp: String::new(),
        origins: Vec::new(),
    });
    Ok((edit, xref))
}

/// Close Reference: with `save`, writes the working set back into the
/// reference's file and loads every reference of that file again (files
/// are written only where `files` is given; refused in words otherwise or
/// when the file cannot be written, the edit staying open); without, the
/// edit is discarded and nothing written. Returns what Save wrote. A `.dwg`
/// whose 3D bodies cannot all go back is refused like the rest
/// ([`close_edit_or_ask`] tells it apart).
pub fn close_edit(
    d: &mut Drafting,
    save: bool,
    files: Option<&XrefFiles>,
) -> Result<Option<Saved>, String> {
    close_edit_or_ask(d, save, files, false).map_err(NotSaved::into_words)
}

/// [`close_edit`], which asks before it leaves a 3D body out (mitcad#6601):
/// the 3D bodies of a `.dwg` go back into it as they were stored; when one
/// cannot, nothing is written and [`NotSaved::AsksAboutBodies`] says which,
/// unless `leave_out_bodies` says to save without them.
pub fn close_edit_or_ask(
    d: &mut Drafting,
    save: bool,
    files: Option<&XrefFiles>,
    leave_out_bodies: bool,
) -> Result<Option<Saved>, NotSaved> {
    let (edit, xref) = xref_edit(d)?;
    if !save {
        d.close_edit(false)?;
        return Ok(None);
    }
    let files = files.ok_or_else(|| NO_FILES.to_string())?;
    // Opened where no file was read: its file resolved now.
    let file = if xref.file.is_empty() {
        files.file(&xref.path)
    } else {
        PathBuf::from(&xref.file)
    };
    let writable = check_writable(&xref.name, &xref.path, &file, files)?;
    if !xref.stamp.is_empty() && file_stamp(&file) != xref.stamp {
        return Err(format!(
            "The drawing file of {}, {}, changed while it was edited: discard the edit and \
             reload the reference.",
            xref.name, xref.path
        )
        .into());
    }
    // The file's handles paired now when they were not as it opened.
    let mut xref = xref;
    if xref.origins.is_empty() && !edit.working.is_empty() {
        let def = d
            .tables
            .blocks
            .get(edit.block)
            .ok_or_else(|| "The drawing has no such block.".to_string())?;
        xref.origins =
            origins(def, &file).ok_or_else(|| changed_on_disk(&xref.name, &xref.path))?;
    }
    let mut source = writable.drawing;
    let counts = write_back(d, &edit, &xref, &mut source)?;
    let not_written = || format!("The drawing file {} could not be written.", xref.path);
    // A `.dwg` is made before anything is written: what the writer left
    // out refuses it, the file and its `.bak` untouched (mitcad#5313), and
    // a 3D body that cannot go back is asked about.
    let mut bodies_left_out = 0;
    let dwg = match writable.format {
        Format::Dxf => None,
        Format::Dwg => {
            let options = crate::dxf::WriteOptions::default();
            let written = crate::dwg::write_with_bodies(&source, &options, None, &writable.bodies)
                .map_err(|_| not_written())?;
            let bodies = left_out_in_words(&written.bodies_left_out);
            bodies_left_out = written.bodies_left_out.values().sum();
            let bytes = dwg_bytes_whole(&xref.name, &xref.path, written)?;
            if bodies_left_out > 0 && !leave_out_bodies {
                return Err(NotSaved::AsksAboutBodies(format!(
                    "{} was not saved: its drawing file {} holds 3D content that cannot be put \
                     back unchanged ({bodies}). Nothing was written.",
                    xref.name, xref.path
                )));
            }
            Some(bytes)
        }
    };
    let backup = file.with_extension("bak");
    std::fs::copy(&file, &backup).map_err(|_| {
        format!(
            "The previous content of {} could not be kept beside it: nothing was written.",
            xref.path
        )
    })?;
    let written = match dwg {
        None => crate::dxf::write_file(&source, &crate::dxf::WriteOptions::default(), &file),
        Some(bytes) => std::fs::write(&file, bytes).map_err(|e| e.to_string()),
    };
    written.map_err(|_| not_written())?;
    d.close_edit(false)?;
    let reloaded = reload_file(d, &file, files);
    Ok(Some(Saved {
        name: xref.name,
        file,
        backup,
        changed: counts.0,
        added: counts.1,
        erased: counts.2,
        reloaded,
        bodies_left_out,
    }))
}

/// The working set's entity placed as the edit opened it from the block's
/// entity (to tell whether it changed since).
fn opened_as(d: &Drafting, e: &Entity, placement: &Placement) -> Option<Entity> {
    let kind = place_kind(&e.kind, placement).ok()?;
    let mut common = e.common.clone();
    place_common(&mut common, placement);
    let mut placed = Entity::new(Handle::NONE, common, kind);
    d.place(&mut placed);
    Some(placed)
}

/// Puts the working set into the drawing read from the reference's file:
/// the changed and new entities mapped back into its coordinates and
/// pasted with their entries (a changed one under its handle in the file),
/// the erased ones taken out; (changed, added, erased).
fn write_back(
    d: &Drafting,
    edit: &crate::blocks::BlockEdit,
    xref: &XrefEdit,
    source: &mut Drafting,
) -> Result<(usize, usize, usize), String> {
    let space = edit.space();
    let placement = edit.placement();
    let back = placement
        .inverse()
        .ok_or_else(|| "A reference scaled to nothing cannot be edited.".to_string())?;
    let def = d
        .tables
        .blocks
        .get(edit.block)
        .ok_or_else(|| "The drawing has no such block.".to_string())?;
    let originals: Vec<&Arc<Entity>> = def.entities.iter().collect();
    let store = d
        .space(&space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let handles = d.edit_entities(edit);
    // The changed and new entities in the block's coordinates, each with
    // its file handle when it has one.
    let mut out: Vec<Entity> = Vec::new();
    let mut origin_of: std::collections::HashMap<Handle, Handle> = Default::default();
    for h in &handles {
        let Some(e) = store.get(*h) else { continue };
        let index = edit.working.iter().position(|w| w == h);
        if let Some(i) = index {
            let same = originals
                .get(i)
                .and_then(|o| opened_as(d, o, &placement))
                .is_some_and(|o| o.kind == e.kind && o.common == e.common);
            if same {
                continue;
            }
            if let Some(origin) = xref.origins.get(i) {
                origin_of.insert(*h, *origin);
            }
        }
        if let EntityKind::Insert(i) = &e.kind
            && crate::blocks::holds(&d.tables, i.block, edit.block)
        {
            return Err(
                "A reference cannot hold a reference of itself, directly or through another \
                 block."
                    .to_string(),
            );
        }
        let kind = place_kind(&e.kind, &back)?;
        let mut common = e.common.clone();
        place_common(&mut common, &back);
        out.push(Entity::new(*h, common, kind));
    }
    let erased: Vec<Handle> = edit
        .working
        .iter()
        .enumerate()
        .filter(|(_, w)| !store.contains(**w))
        .filter_map(|(i, _)| xref.origins.get(i).copied())
        .collect();
    let mut changed = 0;
    let mut added = 0;
    if !out.is_empty() {
        // Copied from a scratch space of this drawing, so that the
        // clipboard takes the entries they use.
        let mut scratch = d.clone();
        let key = (0..)
            .map(|n| format!("*REFEDIT{n}"))
            .find(|k| !scratch.papers.contains_key(k))
            .expect("the numbers go on");
        let taken: Vec<Handle> = out.iter().map(|e| e.handle).collect();
        let items = Store::from_items(out).map_err(|_| "An entity is there twice.".to_string())?;
        scratch.papers.insert(key.clone(), items);
        let mut clip = clipboard::copy(&scratch, &SpaceId::Paper(key), &taken, [0.0, 0.0])?;
        // The file's own names again: `<reference>|Walls` is its `Walls`.
        each_name(&mut clip, |_, name| {
            if depends_on(name, &xref.name) {
                *name = name[xref.name.len() + SEPARATOR.len_utf8()..].to_string();
            }
        });
        // From this drawing's unit back to the file's (the inverse of
        // loading's).
        clip.mm_per_unit = match (source.units().mm_per_unit(), d.units().mm_per_unit()) {
            (Some(from), Some(to)) if from > 0.0 && to > 0.0 => Some(to / from),
            _ => None,
        };
        let paper = (0..)
            .map(|n| format!("*REFEDIT{n}"))
            .find(|k| !source.papers.contains_key(k))
            .expect("the numbers go on");
        source.papers.insert(paper.clone(), Store::new());
        let pasted = clipboard::paste_with(
            source,
            &SpaceId::Paper(paper.clone()),
            &clip,
            [0.0, 0.0],
            false,
        );
        let pasted_store = source.papers.remove(&paper).unwrap_or_default();
        let pasted = pasted?;
        for (copied, h) in clip.entities.iter().zip(&pasted) {
            let Some(e) = pasted_store.get(*h) else {
                continue;
            };
            let mut e: Entity = (**e).clone();
            match origin_of.get(&copied.handle) {
                Some(origin) if source.model.contains(*origin) => {
                    e.handle = *origin;
                    source.place(&mut e);
                    source.model.replace(e);
                    changed += 1;
                }
                _ => {
                    source.model.push(e);
                    added += 1;
                }
            }
        }
    }
    let erased = source.model.remove_many(&erased).len();
    Ok((changed, added, erased))
}

/// Loads every external reference of the drawing whose file is `file`
/// again from it (nested ones too); how many.
fn reload_file(d: &mut Drafting, file: &Path, files: &XrefFiles) -> usize {
    let key = file_key(file);
    let blocks: Vec<Handle> = d
        .tables
        .blocks
        .iter()
        .filter(|b| is_xref(b) && file_key(&files.file(&b.xref_path)) == key)
        .map(|b| b.handle)
        .collect();
    if blocks.is_empty() {
        return 0;
    }
    let Ok(read) = read_reference(file) else {
        return 0;
    };
    let mut n = 0;
    for h in blocks {
        if reload(d, h, &read.drafting).is_ok() {
            set_stamp(d, h, &read.stamp);
            n += 1;
        }
    }
    n
}

// --- The locked drawing ------------------------------------------------------------

/// Whether a change from `before` to `after` changed or erased an entity
/// that an external reference edited in place locks (an entity of the
/// drawing round it, in any space): only the chunks the change touched are
/// looked at.
pub fn locked_changed(before: &Drafting, after: &Drafting) -> bool {
    let (Some(edit), Some(_)) = (
        before.block_edit().filter(|e| e.xref.is_some()),
        after.block_edit().filter(|e| e.xref.is_some()),
    ) else {
        return false;
    };
    let spaces = std::iter::once(SpaceId::Model)
        .chain(before.papers.keys().map(|k| SpaceId::Paper(k.clone())));
    for id in spaces {
        let Some(old) = before.space(&id) else {
            continue;
        };
        let Some(new) = after.space(&id) else {
            return old.iter().any(|e| edit.locks(e.handle));
        };
        let kept: std::collections::HashSet<u64> =
            new.chunk_tokens().iter().map(|t| t.value()).collect();
        for chunk in old.chunks() {
            if kept.contains(&chunk.token().value()) {
                continue;
            }
            for e in chunk.items() {
                if !edit.locks(e.handle) {
                    continue;
                }
                match new.get(e.handle) {
                    None => return true,
                    Some(now) if !Arc::ptr_eq(now, e) && **now != **e => return true,
                    _ => {}
                }
            }
        }
    }
    false
}

/// A selection given to a command while a reference is edited in place:
/// the entities of the reference only; refused in words when it held only
/// locked ones.
pub fn unlocked(d: &Drafting, handles: &[Handle]) -> Result<Vec<Handle>, String> {
    let Some(edit) = d.block_edit().filter(|e| e.xref.is_some()) else {
        return Ok(handles.to_vec());
    };
    let kept: Vec<Handle> = handles
        .iter()
        .copied()
        .filter(|h| !edit.locks(*h))
        .collect();
    if kept.is_empty() && !handles.is_empty() {
        return Err(LOCKED.to_string());
    }
    Ok(kept)
}

#[cfg(test)]
mod tests;
