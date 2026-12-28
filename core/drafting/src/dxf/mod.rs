// SPDX-License-Identifier: MIT
//! A DXF reader into a drafting drawing (mitcad#4736, first cut): an ASCII
//! DXF file's model space, its layers, line types and text styles and its
//! block definitions, with block references kept as references.
//!
//! It stands beside `mitcad-dxf`'s reader, which stays for DXF into a
//! sketch (it flattens: it expands block references, splits polylines
//! into lines and arcs and loses their widths). This one keeps DXF's
//! entities as they are (`crate::entity` is DXF-shaped) and reuses
//! `mitcad-dxf`'s tokenizer and group facts. Written from the DXF
//! reference, not from another program's reader (`docs/development.md`,
//! "Licence policy").
//!
//! What it reads: `LINE`, `ARC`, `CIRCLE`, `LWPOLYLINE` and 2D `POLYLINE`
//! (bulges and widths), `TEXT`, `MTEXT`, `POINT`, `ELLIPSE`, `SPLINE`,
//! `XLINE`, `RAY` and `INSERT` with its `ATTRIB`s, `ATTDEF`, `SOLID`,
//! `TRACE`, `IMAGE`, `TOLERANCE`, `MLINE`, `REGION` (its body as the file
//! has it), `VIEWPORT` and `HATCH` (its loops, pattern lines, seeds,
//! gradient and source entities, mitcad#4746), `DIMENSION` of every kind
//! and `ARC_DIMENSION` with their blocks and overrides (mitcad#4745);
//! the `LAYER`, `LTYPE`, `STYLE` and `DIMSTYLE`
//! tables, block records and `BLOCK`s; groups, image definitions and
//! multiline styles of the `OBJECTS` section; the `HEADER` section into
//! the drawing's header ([`crate::header`], mitcad#4900). Lengths are kept
//! in the file's unit, which `$INSUNITS` makes the drawing's (a file
//! without one is unitless): nothing is converted; angles become
//! radians. Each layout's paper space is read into a paper space of its
//! own, by its block's name (`*Paper_Space` the active one's), in paper
//! millimetres, its name and tab order in [`DxfRead::layouts`]
//! (mitcad#4748), also an empty one a `LAYOUT` names (mitcad#5084). What
//! it does not read yet (3D entities) is counted by
//! type in [`DxfRead::not_read`]; an entity whose groups are wrong is
//! counted in [`DxfRead::defects`] with its line and reason.
//!
//! File fidelity: entities, table entries and objects keep the file's
//! handles, and new handles start past the file's (`$HANDSEED` and every
//! handle it uses); a handle used twice is given a new one and counted
//! ([`DxfRead::handle_clashes`]). Other applications' extended data,
//! extension dictionaries and reactors are kept with what carries them.
//! An entity it does not read, or reads with a defect, is kept as the
//! file has it ([`crate::EntityKind::Unknown`]); every other table record
//! and object as a raw object ([`crate::Drafting::objects`]), the
//! `CLASSES` in the tables. Raw groups are in the file's units. The
//! tables have the file's entries only; what DXF needs and the file
//! lacks (layer `0`, `Continuous`, `Standard` for texts without a style)
//! is added with a warning.
//!
//! The writer ([`write()`], mitcad#4748) writes a drawing back as DXF.

mod read;
// A damaged file's groups mended before they are read (mitcad#5229).
pub(crate) mod recover;
mod sample;
mod viewports;
mod write;

pub(crate) use read::read_pairs;
pub use read::{layout_object, layout_paper, read, read_file};
pub use sample::sample_drawing;
pub use viewports::{
    plain_viewport, show_middle, untwisted, viewport_middle, viewport_ucs, viewport_window,
};
pub use write::{
    LayoutOut, NEW_VERSION, PaperOut, ViewportOut, WriteOptions, block_drawing, dimension_groups,
    dstyle_xdata, version, write, write_block, write_bytes, write_file,
};
// The version written (mitcad#5131).
pub use write::{
    DxfVersion, LeftOut, in_version, nearest_index, regions_left_out, write_block_in,
    written_version,
};
// Write Block (mitcad#5223).
pub use write::{WblockPaths, WblockSource, wblock_drawing, write_wblock};

use std::collections::BTreeMap;

use crate::handle::Handle;
use crate::space::Drafting;

/// What a reading gave.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfRead {
    /// The drawing: the file's model space in its model space, its tables
    /// and blocks.
    pub drafting: Drafting,
    /// Entities read, by DXF type (block definitions' entities included).
    pub read: BTreeMap<String, usize>,
    /// Entities this reader does not read yet, by what they are
    /// (`OLE2FRAME`, `3D POLYLINE`, …): kept as the file has them, but
    /// those of a block without its record, which are left out.
    pub not_read: BTreeMap<String, usize>,
    /// Entities whose groups are wrong, the file's defects: kept as the
    /// file has them.
    pub defects: Vec<Defect>,
    /// Notes on what was read otherwise than the file says (an unknown
    /// line type taken by layer, …), each once.
    pub warnings: Vec<String>,
    /// Handles the file uses more than once (a damaged file): the later
    /// owners were given new handles, said in [`DxfRead::warnings`].
    pub handle_clashes: usize,
    /// The file's layouts in tab order (mitcad#4748): each paper space
    /// read, by its key in `Drafting::papers`; a paper space a `LAYOUT`
    /// names is one also when it is empty (mitcad#5084).
    pub layouts: Vec<LayoutRead>,
    /// The regions whose body MitCad cannot read (mitcad#5317), by their
    /// handles in the drawing, in the model space, the paper spaces and
    /// the blocks: kept as the file has them and drawn as nothing, counted
    /// in words by [`DxfRead::unread_regions_note`].
    pub unread_regions: Vec<Handle>,
}

/// A layout of a file: its paper space's key, its name, tab order and
/// paper.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutRead {
    /// The paper space's key (its block's name, `*Paper_Space` the active
    /// layout's).
    pub key: String,
    /// The `LAYOUT` object's name.
    pub name: String,
    /// The tab order (DXF 71).
    pub tab: i64,
    /// Its paper (mitcad#5032): the size of its sheet; None when the file
    /// gives neither a paper size nor limits.
    pub paper: Option<LayoutPaper>,
}

/// A layout's paper as its sheet takes it (mitcad#5032, [`layout_paper`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutPaper {
    /// The sheet's width and height, millimeters, as it lies: the paper
    /// (DXF 44, 45) turned by its rotation (73).
    pub width: f64,
    pub height: f64,
    /// Taken from the layout's limits (10/20 to 11/21): the file gives no
    /// paper size.
    pub from_limits: bool,
}

impl DxfRead {
    /// How many entities were read.
    pub fn read_count(&self) -> usize {
        self.read.values().sum()
    }

    /// How many entities were not read: not read yet or defective.
    pub fn refused_count(&self) -> usize {
        self.not_read.values().sum::<usize>() + self.defects.len()
    }

    /// The import's note on the regions whose body MitCad cannot read
    /// (mitcad#5317), in words without their handles (those are in
    /// [`DxfRead::unread_regions`]); None when every region was read.
    pub fn unread_regions_note(&self) -> Option<String> {
        unread_regions_note(self.unread_regions.len())
    }
}

/// The note on `n` regions whose body MitCad cannot read; None for none.
pub fn unread_regions_note(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 region could not be read: it is kept as stored and not drawn".to_string()),
        n => Some(format!(
            "{n} regions could not be read: they are kept as stored and not drawn"
        )),
    }
}

/// An entity left out for a defect of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defect {
    /// The line of its type's group in the file.
    pub line: usize,
    /// Its DXF type.
    pub kind: String,
    pub reason: String,
}

#[cfg(test)]
mod tests;
// File fidelity and the further entity kinds (follow-up of mitcad#4733).
#[cfg(test)]
mod fidelity_tests;
// Leaders, multileaders, tables and their styles (mitcad#4744).
#[cfg(test)]
mod annotation_tests;
// Complex line types' shapes and texts (mitcad#4903).
#[cfg(test)]
mod linetype_tests;
// Dimensions (mitcad#4745).
#[cfg(test)]
mod dimension_tests;
// The writer (mitcad#4748).
#[cfg(test)]
mod write_tests;
// A layout's paper size read and written (mitcad#5032).
#[cfg(test)]
mod layout_paper_tests;
// Objects whose owner is gone left out of a written file (mitcad#5065).
#[cfg(test)]
mod orphan_tests;
// A block's draw order through files (mitcad#6406).
#[cfg(test)]
mod draw_order_tests;
// DXF files a strict reader opens (mitcad#5033).
#[cfg(test)]
mod strict_tests;
// Layouts with empty paper spaces read as layouts and written back
// (mitcad#5084).
#[cfg(test)]
mod empty_layout_tests;
// A file's layouts written as the drawing's sheets are: deleted, moved
// (mitcad#5105).
#[cfg(test)]
mod sheet_layout_tests;
// The format's own constraint objects: kept raw, counted in the import's
// and the export's notes (mitcad#5117), and their tests.
#[cfg(test)]
pub(crate) mod constraint_tests;
pub mod constraints;
// The version written chosen, in that version's form (mitcad#5131).
#[cfg(test)]
mod version_tests;
// The format's constraint groups read from their stored bytes, and those
// kept left out once the drawing changed what they hold (mitcad#5117), and
// their tests.
#[cfg(test)]
pub(crate) mod native_constraint_tests;
pub mod native_constraints;
// The annotative decomposition's mark left out of a written file
// (mitcad#5154).
#[cfg(test)]
mod decomposition_tests;
// Kept objects without their kind's subclass groups written as proxy
// objects (mitcad#5165).
#[cfg(test)]
mod kept_object_tests;
// Multiline texts' spacing styles, masks and columns read and written
// in each version (mitcad#5222).
#[cfg(test)]
mod mtext_tests;

// Write Block: a block, objects or the drawing with what they use
// (mitcad#5223).
#[cfg(test)]
mod wblock_tests;

// Recover of a damaged DXF file (mitcad#5229).
#[cfg(test)]
mod recover_tests;

// Write Block: what goes in only when used, and its files read back and
// compared with the source (mitcad#5322).
#[cfg(test)]
mod wblock_read_back_tests;
