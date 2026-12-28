// SPDX-License-Identifier: MIT
//! The 3D entities of a drawing carried through its 2D content
//! (mitcad#6601): solids, bodies, regions out of the drawing's plane,
//! surfaces, meshes and 3D faces are the 3D import's, so
//! [`crate::to_dxf`] decodes none of them, and a drawing saved back into
//! its own file must not lose them. [`crate::to_dxf::convert_with_bodies`]
//! gives each as it is stored in the file (its bytes, and from R2013 on
//! its body in the data storage), and
//! [`crate::from_dxf::write_with_bodies`] puts them back as they were.
//!
//! Among DXF's groups each has a record of its own kind ([`RECORD`]) in
//! the `OBJECTS` section: its handle, its reactors and extension
//! dictionary, the block record it is in (a mesh's vertex: its mesh) and
//! its type's name (1). The record holds the entity's place in the
//! drawing, so that what belongs to it or names it stays; the bytes go
//! beside the groups.
//!
//! An entity goes back unchanged or not at all: one that cannot is counted
//! in [`crate::from_dxf::Written::bodies_left_out`], for the save to ask.

use std::collections::BTreeMap;

use crate::Version;

/// The kind of a carried entity's record in the `OBJECTS` section. No DXF
/// file has it: only the groups a drawing goes back into its own `.dwg`
/// from.
pub const RECORD: &str = "MITCAD_DWG_ENTITY";

/// What an object that could not be read at all is counted as: it may
/// have been a 3D entity.
pub const UNREADABLE: &str = "UNREADABLE";

/// A 3D entity as its file stores it.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// Its DXF type.
    pub kind: String,
    /// Its object type in the file (a class's number from 500 on).
    pub type_code: u16,
    /// Its bytes, from its type on.
    pub bytes: Vec<u8>,
    /// Its handle stream's size in bits (R2010 on).
    pub handle_bits: Option<usize>,
    /// Its body in the file's data storage (R2013 on), when it is there.
    pub storage: Option<Vec<u8>>,
    /// Whether all of it was read: false when its body should be in the
    /// data storage and is not.
    pub whole: bool,
    /// The mesh a vertex, or a mesh's end, belongs to.
    pub part_of: Option<u64>,
    /// The entity before it in its block's order (0 for none).
    pub after: u64,
    /// The objects it needs: its layer, line type, material and plot style
    /// and every other object its own data names by a hard pointer or
    /// owns, of those the file had.
    pub needs: Vec<u64>,
}

impl Body {
    /// Its kind as it is counted: a mesh apart from the polylines.
    pub fn counted_as(&self) -> &str {
        if self.kind == "POLYLINE" {
            MESH
        } else {
            &self.kind
        }
    }
}

/// A polygon or polyface mesh's kind as it is counted.
pub const MESH: &str = "POLYLINE (mesh)";

/// The 3D entities of a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bodies {
    /// The file's version, the only one their bytes are of.
    pub version: Option<Version>,
    /// Each by its handle, a mesh's vertices and end too.
    pub entities: BTreeMap<u64, Body>,
    /// Those that could not be read at all, by kind.
    pub unreadable: BTreeMap<String, usize>,
}

impl Bodies {
    /// Whether the file has none.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty() && self.unreadable.is_empty()
    }
}
