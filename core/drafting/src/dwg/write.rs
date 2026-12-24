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
//! version they came in; from an R2007 or R2010 drawing into an R2013 one
//! they go as proxies of their class with their data as it was. A
//! region's body goes in the entity up to R2010 and into the file's data
//! storage from R2013 on.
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

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use mitcad_dwg::Version;
use mitcad_dwg::from_dxf::{self, COMPLETE, Options, VERSIONS};

use crate::dxf::{DxfVersion, WriteOptions, in_version, version as dxf_version, write_bytes};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::space::Drafting;
use crate::store::Store;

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
    let (bare, multileaders) = in_dwg_form(d, v);
    let d: &Drafting = &bare;
    // R2018's columns go as the DXF's embedded object, which the DWG
    // writer writes as the object's own fields (mitcad#5254).
    let text = write_bytes(d, &options);
    let pairs = mitcad_dxf::tokenize(&text).map_err(|e| e.to_string())?;
    // The objects kept as stored are valid in the version they came in
    // only: one the reader does not read keeps them all out.
    let kept_version = own_version(d).unwrap_or(Version::R13);
    let written = from_dxf::write(
        &pairs,
        &Options {
            version: v,
            kept_version: Some(kept_version),
            time: None,
        },
    )
    .map_err(|e| e.to_string())?;
    let mut left_out = written.left_out;
    let (_, formed) = in_version(d, form.code());
    let mut warnings = written.warnings;
    if multileaders > 0 {
        *left_out.entry("MULTILEADER".to_string()).or_default() += multileaders;
        warnings.push(format!("MULTILEADER left out: {}", from_dxf::REFUSED));
    }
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
        warnings,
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

/// The drawing a `.dwg` of `v` is written from, and how many multileaders
/// it left out (mitcad#4877): in the versions whose multileaders the DWG
/// writer leaves out ([`from_dxf::refused`]: R2010 on) the drawing
/// without them ([`without_multileaders`]); else the drawing as it is:
/// R2007 has them, and in R2000 and R2004, which have no multileaders,
/// the DXF writer's form of the version gives each as its older
/// equivalent (a leader with its multiline text or block reference,
/// linked both ways), which a strict reader opens in a `.dwg` of those
/// versions.
pub(crate) fn in_dwg_form(d: &Drafting, v: Version) -> (Cow<'_, Drafting>, usize) {
    if from_dxf::refused("MULTILEADER", v) {
        without_multileaders(d)
    } else {
        (Cow::Borrowed(d), 0)
    }
}

/// A drawing without its multileaders, and how many there were
/// (mitcad#4877): a `.dwg` of R2010 on has none, the layout of one there
/// not checked against another program's drawing ([`from_dxf::refused`]);
/// one of R2007 has them, one of R2000 or R2004 has each as its older
/// form ([`in_dwg_form`]), and a `.dxf` keeps them. From the model space,
/// the paper spaces and the blocks, as an erased entity goes.
pub(crate) fn without_multileaders(d: &Drafting) -> (Cow<'_, Drafting>, usize) {
    fn of(store: &Store<Entity>) -> Vec<Handle> {
        store
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::MLeader(_)))
            .map(|e| e.handle)
            .collect()
    }
    let mut n = 0;
    let mut out: Option<Drafting> = None;
    let gone = of(&d.model);
    if !gone.is_empty() {
        n += gone.len();
        out.get_or_insert_with(|| d.clone())
            .model
            .remove_many(&gone);
    }
    for (key, store) in &d.papers {
        let gone = of(store);
        if gone.is_empty() {
            continue;
        }
        n += gone.len();
        if let Some(s) = out.get_or_insert_with(|| d.clone()).papers.get_mut(key) {
            s.remove_many(&gone);
        }
    }
    let mut tables = None;
    for block in d.tables.blocks.iter() {
        let gone = of(&block.entities);
        if gone.is_empty() {
            continue;
        }
        n += gone.len();
        let t = tables.get_or_insert_with(|| (*d.tables).clone());
        if let Some(b) = t.blocks.get_mut(block.handle) {
            b.entities.remove_many(&gone);
        }
    }
    if let Some(t) = tables {
        out.get_or_insert_with(|| d.clone()).tables = Arc::new(t);
    }
    match out {
        Some(d) => (Cow::Owned(d), n),
        None => (Cow::Borrowed(d), n),
    }
}
