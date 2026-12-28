// SPDX-License-Identifier: MIT
//! A drafting drawing written as a `.dwg` file (mitcad#4877): the DXF
//! writer ([`crate::dxf::write_bytes`]) writes it in the form of the
//! version chosen ([`crate::dxf::in_version`]): its model space, each
//! sheet's paper space as a layout with its viewports, the tables,
//! blocks, groups, styles and every object the store holds, MitCad's
//! constraint records among them; `mitcad-dwg`'s writer
//! ([`mitcad_dwg::from_dxf`]) writes those groups as the drawing's
//! objects, each where the DWG reader reads it back. Objects a `.dwg`
//! file gave that the reader keeps as stored (proxies, the format's
//! constraint groups and the rest of the associative framework) go back
//! as they were, under their own types, when the file is written in the
//! version they came in; into another version from R2004 on they go as
//! proxies of their class with their data as it was. A region's body goes
//! in the entity up to R2010 and into the file's data storage from R2013
//! on. A drawing saved back into its own file has its 3D entities back as
//! they were stored ([`write_with_bodies`], mitcad#6601).
//!
//! Multiline texts (mitcad#5249): their spacing style and factor from
//! R2000 on, their mask from R2004 on and their defined height from R2007
//! on are the object's own fields; their columns are a text per column in
//! R2000 and R2004 (which have none), the text with its linked column
//! texts and the `ACAD` extended data in R2010 and R2013, and in R2018
//! the object's own fields after its background (mitcad#5254), which the
//! DWG writer writes from the DXF's embedded object and the DWG reader
//! reads back as it. What the version's form left out or wrote otherwise
//! is in the notes ([`DwgWritten::notes`]).

use std::collections::BTreeMap;
use std::path::Path;

use mitcad_dwg::Version;
use mitcad_dwg::bodies::Bodies;
use mitcad_dwg::from_dxf::{self, COMPLETE, Options, VERSIONS};

use crate::dxf::{DxfVersion, WriteOptions, in_version, version as dxf_version, write_bytes};
use crate::space::Drafting;

/// A drawing written.
#[derive(Clone, Debug, PartialEq)]
pub struct DwgWritten {
    /// The version written.
    pub version: Version,
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// What was left out, by DXF type: what the version has no place for,
    /// and what the writer has no layout for.
    pub left_out: BTreeMap<String, usize>,
    /// The 3D entities of the file the drawing was read from that could not
    /// go back into it unchanged, by DXF type ([`write_with_bodies`]).
    pub bodies_left_out: BTreeMap<String, usize>,
    /// Notes of the writing, each once.
    pub warnings: Vec<String>,
    /// What the version's form left out or wrote otherwise, in words for
    /// the person who saved the file (mitcad#5249): masks, transparencies
    /// and true colors the version has no place for, multiline texts
    /// with columns written as a text per column (R2000 and R2004).
    pub notes: Vec<String>,
}

/// The drawing's own version (its `$ACADVER`), when it is one the DWG
/// reader reads.
pub fn own_version(d: &Drafting) -> Option<Version> {
    Version::from_id(&dxf_version(d))
}

/// The version a drawing is written in when none is chosen: its own when
/// it is one written, else R2000, the version written whole.
pub fn default_version(d: &Drafting) -> Version {
    own_version(d)
        .filter(|v| VERSIONS.contains(v))
        .unwrap_or(COMPLETE)
}

/// Writes a drawing as the bytes of a `.dwg` file in `version` (None: its
/// own, [`default_version`]), its layouts as `options` names them (their
/// version is `version`'s). Refused for a version not written (R13, R14).
pub fn write(
    d: &Drafting,
    options: &WriteOptions,
    version: Option<Version>,
) -> Result<DwgWritten, String> {
    write_with_bodies(d, options, version, &Bodies::default())
}

/// [`write`], the 3D entities of the file the drawing was read from
/// ([`super::read_with_bodies`]) back in it as they were stored, each at
/// its place (mitcad#6601); one that cannot go back unchanged is left out
/// and counted ([`DwgWritten::bodies_left_out`]), for the save to ask.
pub fn write_with_bodies(
    d: &Drafting,
    options: &WriteOptions,
    version: Option<Version>,
    bodies: &Bodies,
) -> Result<DwgWritten, String> {
    let v = version.unwrap_or_else(|| default_version(d));
    if !VERSIONS.contains(&v) {
        return Err(format!("{} drawings are not written", v.name()));
    }
    let form = DxfVersion::of_code(v.id())
        .ok_or_else(|| format!("{} drawings are not written", v.name()))?;
    let options = WriteOptions {
        version: Some(form),
        ..options.clone()
    };
    // R2018's columns go as the DXF's embedded object, which the DWG
    // writer writes as the object's own fields (mitcad#5254).
    let text = write_bytes(d, &options);
    let pairs = mitcad_dxf::tokenize(&text).map_err(|e| e.to_string())?;
    // The objects kept as stored are valid in the version they came in
    // only: one the reader does not read keeps them all out.
    let kept_version = own_version(d).unwrap_or(Version::R13);
    let written = from_dxf::write_with_bodies(
        &pairs,
        &Options {
            version: v,
            kept_version: Some(kept_version),
            time: None,
        },
        bodies,
    )
    .map_err(|e| e.to_string())?;
    let mut left_out = written.left_out;
    let (_, formed) = in_version(d, form.code());
    let notes = formed.notes_in(form.code(), "DWG");
    // The regions the DXF form has no longer (mitcad#6171): the DWG writer
    // did not see them, so its own count lacks them.
    if formed.regions_left_out() > 0 {
        *left_out.entry("REGION".to_string()).or_default() += formed.regions_left_out();
    }
    for (kind, n) in formed.entities {
        *left_out.entry(kind).or_default() += n;
    }
    Ok(DwgWritten {
        version: v,
        bytes: written.bytes,
        left_out,
        bodies_left_out: written.bodies_left_out,
        warnings: written.warnings,
        notes,
    })
}

/// Writes a drawing to a `.dwg` file ([`write`]).
pub fn write_file(
    d: &Drafting,
    options: &WriteOptions,
    version: Option<Version>,
    path: impl AsRef<Path>,
) -> Result<DwgWritten, String> {
    let path = path.as_ref();
    let written = write(d, options, version).map_err(|e| format!("{}: {e}", path.display()))?;
    std::fs::write(path, &written.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(written)
}
