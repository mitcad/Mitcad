// SPDX-License-Identifier: MIT
//! A `.dwg` drawing's 2D content into a drafting drawing (mitcad#4752):
//! `mitcad-dwg` decodes every object of the file into the groups DXF gives
//! it ([`mitcad_dwg::to_dxf`]) and the DXF reader ([`crate::dxf`]) reads
//! them as it reads a `.dxf`: the model space, each layout's paper space
//! (its layout a sheet), blocks with their attributes, the tables
//! (layers, line types, text and dimension styles), groups, image
//! definitions and multiline styles; versions R13 to R2018.
//!
//! What the 2D read leaves: 3D entities (solids, bodies, regions out of
//! the drawing's plane, surfaces, meshes, 3D faces) are the 3D import's
//! (`import_dwg`), counted
//! in [`DwgRead::three_d`]; a drawing read to be saved back into its own
//! file ([`read_with_bodies`]) has them beside it, as the file stores
//! them; entities lifted off the plane (an elevation, a
//! 3D polyline) are drawn flat and counted ([`DwgRead::flattened`]); an
//! entity of a class the reader does not decode is kept as stored, drawn
//! by its proxy graphics where it has them ([`DwgRead::proxies`]), and
//! every object it does not decode is kept as stored for the DWG writer
//! ([`DwgRead::kept`]).

use std::collections::BTreeMap;
use std::path::Path;

pub use mitcad_dwg::Version;
use mitcad_dwg::bodies::Bodies;

use crate::dxf::{DxfRead, read_pairs};

/// What a reading gave.
#[derive(Clone, Debug, PartialEq)]
pub struct DwgRead {
    /// The drawing's format version.
    pub version: Version,
    /// The drawing as the DXF reader read the file's content: its
    /// entities, layouts, defects (each one's `line` is its object's
    /// handle) and warnings.
    pub dxf: DxfRead,
    /// Entities shown only through their proxy graphics.
    pub proxies: usize,
    /// Objects and entities kept as stored, by type.
    pub kept: BTreeMap<String, usize>,
    /// Entities kept as stored without proxy graphics, drawn by nothing,
    /// by type (counted in `kept` too); the warnings say why each type is.
    pub not_drawn: BTreeMap<String, usize>,
    /// The drawing's 2D content: its entities in its plane or parallel to
    /// it, decoded or shown by their proxy graphics (block references,
    /// viewports, polylines' vertices and lines rising off the plane none
    /// by themselves); none for a drawing with only 3D content.
    pub plane_entities: usize,
    /// Entities lifted off the drawing's plane, drawn flat.
    pub flattened: usize,
    /// 3D entities left to the 3D import, by type.
    pub three_d: BTreeMap<String, usize>,
    /// Objects of the file that could not be read at all.
    pub failed: usize,
    /// Notes of the file's decoding, each once.
    pub warnings: Vec<String>,
}

impl DwgRead {
    /// The import's notes for the person who opened the file, in words:
    /// what is drawn otherwise than the file has it.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let plural = |n: usize, one: &str, many: &str| {
            if n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {many}")
            }
        };
        if self.proxies > 0 {
            out.push(format!(
                "{} shown only by the drawing's stored graphics (read only)",
                plural(self.proxies, "item is", "items are")
            ));
        }
        let hidden: usize = self.not_drawn.values().sum();
        if hidden > 0 {
            out.push(format!(
                "{} kept as stored but not drawn: {} (the warnings say why)",
                plural(hidden, "item", "items"),
                self.not_drawn
                    .keys()
                    .map(String::as_str)
                    .map(kind_in_words)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if self.flattened > 0 {
            out.push(format!(
                "{} lifted off the drawing's plane drawn flat",
                plural(self.flattened, "item", "items")
            ));
        }
        let solids: usize = self.three_d.values().sum();
        if solids > 0 {
            out.push(format!(
                "{} left to the 3D import",
                plural(solids, "3D item", "3D items")
            ));
        }
        if self.failed > 0 {
            out.push(format!(
                "{} of the file could not be read",
                plural(self.failed, "object", "objects")
            ));
        }
        out
    }
}

/// A DWG type in words for the notes (a type not named here by its own
/// name, lower case).
fn kind_in_words(kind: &str) -> String {
    match kind {
        "ACAD_TABLE" => "tables".to_string(),
        "MULTILEADER" => "multileaders".to_string(),
        "ARC_DIMENSION" => "arc length dimensions".to_string(),
        other => other.to_ascii_lowercase(),
    }
}

/// Reads the bytes of a `.dwg` drawing into a drafting drawing. Refused
/// when the file is no drawing of a version it reads.
pub fn read(bytes: &[u8]) -> Result<DwgRead, String> {
    let c = mitcad_dwg::to_dxf::convert(bytes).map_err(|e| e.to_string())?;
    read_converted(c)
}

/// [`read`], with the drawing's 3D entities as the file stores them
/// ([`mitcad_dwg::bodies`], mitcad#6601), for [`write_with_bodies`] to put
/// back into the same file: the drawing holds a record of each among its
/// raw objects, which no other file takes.
pub fn read_with_bodies(bytes: &[u8]) -> Result<(DwgRead, Bodies), String> {
    let (c, bodies) = mitcad_dwg::to_dxf::convert_with_bodies(bytes).map_err(|e| e.to_string())?;
    Ok((read_converted(c)?, bodies))
}

/// Reads a damaged `.dwg` drawing as far as it can be read (Recover,
/// mitcad#5229; [`mitcad_dwg::recover`]): the drawing and what was found
/// damaged. Refused when nothing of it can be found.
pub fn recover(bytes: &[u8]) -> Result<(DwgRead, mitcad_dwg::recover::Damage), String> {
    let r = mitcad_dwg::recover::recover(bytes).map_err(|e| e.to_string())?;
    Ok((read_converted(r.converted)?, r.damage))
}

fn read_converted(c: mitcad_dwg::to_dxf::Converted) -> Result<DwgRead, String> {
    let dxf = read_pairs(&c.pairs)?;
    Ok(DwgRead {
        version: c.version,
        dxf,
        proxies: c.proxies,
        kept: c.kept_raw,
        not_drawn: c.not_drawn,
        plane_entities: c.plane_entities,
        flattened: c.flattened,
        three_d: c.three_d,
        failed: c.failed,
        warnings: c.warnings,
    })
}

/// Reads a `.dwg` file into a drafting drawing.
pub fn read_file(path: impl AsRef<Path>) -> Result<DwgRead, String> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    read(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests;

// The drawing written as a `.dwg` file (mitcad#4877).
mod write;
pub use write::{DwgWritten, default_version, own_version, write, write_file, write_with_bodies};

#[cfg(test)]
mod probe_file_tests;
#[cfg(test)]
mod write_tests;

// Views and viewport configurations through `.dwg` and `.dxf` (mitcad#4877).
#[cfg(test)]
mod view_tests;

// Multileaders in a `.dwg` written (mitcad#4877).
#[cfg(test)]
mod mleader_tests;

// Saved layer states through a `.dwg` (mitcad#5323).
#[cfg(test)]
mod layer_state_tests;
