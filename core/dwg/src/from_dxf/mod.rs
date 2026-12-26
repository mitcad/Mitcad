// SPDX-License-Identifier: MIT
//! DXF's groups written as a `.dwg` drawing (mitcad#4877): the inverse of
//! [`crate::to_dxf`]. A drawing's DXF groups (the drafting crate's DXF
//! writer's: its header, classes, tables, blocks, model space, the paper
//! spaces of its layouts and its objects) become the objects of a `.dwg`
//! file, each field written where the reader ([`crate::to_dxf`]) reads it
//! back to the same group: the reader is the oracle. No other writer's code
//! is used; the format's facts are the specification's, as the reader has
//! them.
//!
//! What is written, in every version of [`VERSIONS`] but where it says so:
//!
//! - the table controls and entries: block records (with their blocks'
//!   own data and their entities), layers, text styles, line types, named
//!   UCSs, applications and dimension styles ([`tables`]); named views and
//!   the viewport table's entries: the active viewport, the tiles of a
//!   tiled configuration and every named configuration ([`views`]);
//! - the entities the reader decodes ([`entities`]): lines, arcs, circles,
//!   points, ellipses, splines, solids and traces, construction lines and
//!   rays, light and 2D polylines with their vertices, block references
//!   with their attributes and attribute definitions, texts, multiline
//!   texts, leaders, tolerances, dimensions of every kind and arc length
//!   dimensions, hatches, viewports, multilines, images and wipeouts,
//!   tables in R2007 ([`table`]); regions with their body's text form up
//!   to R2010 and its binary form, in the data storage, from R2013 on
//!   ([`region`]);
//! - the objects the reader decodes ([`objects`]): dictionaries (with a
//!   default too), placeholders, dictionary variables, layouts with their
//!   plot settings, the view they plot and from R2004 on their viewports,
//!   groups, multiline styles, image definitions, scales, extended
//!   records (MitCad's constraint records among them), table styles from
//!   R2004 ([`table`]), fields and the field list from R2004 ([`field`]:
//!   a field's evaluated text as it was, MitCad does not evaluate fields),
//!   image definition reactors and the annotative context data of texts,
//!   multiline texts, aligned and radial dimensions, block references
//!   and hatches ([`context`]), the draw order of a block's entities, the
//!   raster variables and named page setups (mitcad#6406);
//! - multileader styles from R2007 on, and in R2007 multileaders and their
//!   annotative context data ([`mleader`]); a file of R2000 or R2004 has
//!   none of them, so they are left out of it and counted (the drafting
//!   crate's `.dxf` and `.dwg` give the multileaders there as leaders with
//!   their texts or block references);
//! - an object or entity kept as stored (`{MITCAD_DWG`, the reader's
//!   [`crate::to_dxf`] keeps the objects it does not decode so: proxies, the
//!   associative framework's constraint groups, variables, dependencies and
//!   networks), its stored bytes as they were, under its own type, when the
//!   file is written in the version they were stored in (the group's own,
//!   else [`Options::kept_version`]); an object stored in R2007 or R2010
//!   goes into a file of R2013 as a proxy object of its class, its data,
//!   strings and handles as they were ([`proxy`]);
//! - each object's extended data, reactors and extension dictionary.
//!
//! What only a left-out entity or object owned (its extension dictionary
//! with all under it, a table's fields) is left out with it and counted,
//! and dictionaries, groups, field lists, reactors and extension
//! dictionaries name only objects the file has ([`belongings`],
//! mitcad#6524), and so do hatches, leaders, viewports, images and fields
//! in their own data (mitcad#6533), tables, multileaders and their styles,
//! context data and multilines, and layers' and entities' materials and
//! plot styles (mitcad#6535), dimension styles, coordinate systems, block
//! records, line types, views, viewport table entries, layouts and the
//! header (mitcad#6548), page setups, extended records and every object's
//! extended data (mitcad#6551). Whether an entity is written is known
//! before anything is ([`entities`]), so its block's list, its layout's
//! viewports and the links beside it name only those written.
//!
//! What is left out and counted in [`Written::left_out`], each with the
//! reason: what the version has no place for (tables, table styles, fields
//! and the field list in R2000; multileaders, their styles and context
//! data in R2000 and R2004); a region without its body in the version's
//! form; the context data of other kinds (a hatch's per view, a multiline
//! text's with columns, the other dimensions'); what is kept as stored and
//! does not go into the version as a proxy ([`proxy::NOT_WRITTEN`]); any
//! other object or entity without a layout here; and the kinds whose
//! layout in the version could not be checked against another program's
//! drawing ([`refused`]): tables in R2004 and from R2010 on, multileaders
//! and their context data from R2010 on.
//!
//! The file: R2000 ([`COMPLETE`]) is written whole, as
//! [`crate::write::drawing`] writes it (the header variables in full, the
//! object free space and template records and the preview); R2004, R2010,
//! R2013 and R2018 whole too, in the container a strict reader takes
//! ([`crate::write::assemble_r2004`]: the header variables in full, the
//! auxiliary header, an empty preview, the summary and application
//! information from R2007 on, no file dependencies, the revision history,
//! the object free space and template records and from R2013 the data
//! storage with the regions' bodies, [`crate::datastore`]); R2007 in its
//! own container ([`crate::r2007::assemble`]: the same sections as
//! R2010's but the data storage, with its Reed-Solomon codes, its pages'
//! checksums and the CRCs of its pages, its maps and its file header).

mod belongings;
mod common;
mod context;
mod entities;
mod field;
mod mleader;
mod objects;
mod proxy;
mod region;
mod table;
mod tables;
mod views;

#[cfg(test)]
mod kinds_tests;
#[cfg(test)]
mod mleader_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod probe_file_tests;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;
// Saved layer states through a `.dwg` (mitcad#5323).
#[cfg(test)]
mod layer_state_tests;
// A hatch's spline edges and boundary objects (mitcad#6536).
#[cfg(test)]
mod hatch_tests;
// What a left-out entity owned and what names it (mitcad#6524).
#[cfg(test)]
mod belongings_tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use mitcad_dxf::{Pair, records, sections};

use crate::bits::{BitReader, BitWriter, write_modular_char, write_modular_short};
use crate::classes::Class;
use crate::fixture::ObjectWriter;
use crate::write::{Fnv, HeaderHandles, HeaderR2000, guid, julian};
use crate::{DwgError, Version};

/// The versions written.
pub const VERSIONS: [Version; 6] = [
    Version::R2000,
    Version::R2004,
    Version::R2007,
    Version::R2010,
    Version::R2013,
    Version::R2018,
];

/// The version a drawing without one of its own is written in: R2000,
/// written whole (its header variables in full and every section of its
/// file), the one the most readers take.
pub const COMPLETE: Version = Version::R2000;

/// How the groups are written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// The version of the file.
    pub version: Version,
    /// The version the objects kept as stored (`{MITCAD_DWG`) were stored
    /// in (the drawing's own, when it came from a `.dwg`): they are written
    /// back only into a file of that version. None: the version written.
    pub kept_version: Option<Version>,
    /// When the drawing was written, seconds since 1970-01-01 UTC; None:
    /// now.
    pub time: Option<f64>,
}

impl Options {
    pub fn new(version: Version) -> Options {
        Options {
            version,
            kept_version: None,
            time: None,
        }
    }
}

/// A file written.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub version: Version,
    pub bytes: Vec<u8>,
    /// Objects written.
    pub objects: usize,
    /// What was left out, by DXF type (an object kept as stored by its
    /// type, with ` (stored in <version>)`).
    pub left_out: BTreeMap<String, usize>,
    /// Notes of the writing, each once.
    pub warnings: Vec<String>,
}

/// The kinds left out of a file of `v` though laid out here
/// (mitcad#4877): no drawing of the format's own of that version was
/// there to check the layout against, and one wrong record makes a
/// strict reader refuse the whole file. Two wrong records were found
/// against the specification and the format's drawings and mended
/// (mitcad#6406): a text cell of R2004 lacked its field's handle, and the
/// class records of tables and multileaders their flags, version, object
/// count and application. Whether that was all, a strict reader's opening
/// of the `layout-*` probe files tells, each of which has one unchecked
/// kind only ([`Beyond`], mitcad#6522). A table is checked in R2007 only
/// (none read is of R2004 or of R2010 or later, nor is any table content
/// kept beside one of R2007), a multileader likewise (its data of its own
/// scale has neither the scale's handle nor the flags the specification
/// gives it: `core/dwg/README.md`). Their layouts stay, for their tests
/// ([`write_beyond`]) and the work on them. Kept as stored, in the
/// version they came in, they go back as they were. A version that has
/// no such kind at all is not this list's
/// ([`mleader::needs_r2007`], [`table::needs_r2004`]).
pub fn refused(kind: &str, v: Version) -> bool {
    match kind {
        "ACAD_TABLE" => v == Version::R2004 || v >= Version::R2010,
        "MULTILEADER" | "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS" => v >= Version::R2010,
        _ => false,
    }
}

/// Why a kind [`refused`] is left out.
pub const REFUSED: &str =
    "its layout in this version is not checked against another program's drawing";

/// Writes a drawing's DXF groups as a `.dwg` file.
pub fn write(pairs: &[Pair], options: &Options) -> Result<Written, DwgError> {
    write_with(pairs, options, Beyond::default())
}

/// What a layout's test writes beyond a drawing's file, nothing by default
/// (mitcad#6522). Each unchecked layout is turned on by itself: a strict
/// reader's refusal of a file kept for it is then about that layout, not
/// about another one beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Beyond {
    /// Tables in the versions [`refused`] leaves them out of.
    pub tables: bool,
    /// Multileaders and their context data in the versions [`refused`]
    /// leaves them out of.
    pub multileaders: bool,
    /// Objects kept as stored as proxies in every pair of versions
    /// ([`proxy`]).
    pub kept_objects: bool,
    /// Entities kept as stored likewise.
    pub kept_entities: bool,
    /// A table cell's override of its alignment as the specification has
    /// it (a raw short), not as R2007's drawings do (a bit short).
    pub raw_alignment: bool,
    /// From R2010 on a table without its block reference's part, which the
    /// specification does not list there (up to R2007 it does).
    pub no_reference: bool,
}

/// [`write`] with what `beyond` turns on: for the layouts' tests.
#[cfg(test)]
pub(crate) fn write_beyond(
    pairs: &[Pair],
    options: &Options,
    beyond: Beyond,
) -> Result<Written, DwgError> {
    write_with(pairs, options, beyond)
}

fn write_with(pairs: &[Pair], options: &Options, beyond: Beyond) -> Result<Written, DwgError> {
    let v = options.version;
    if !VERSIONS.contains(&v) {
        return Err(DwgError::Unsupported(format!(
            "writing {} drawings",
            v.name()
        )));
    }
    let mut doc = Doc::parse(pairs)?;
    let mut cx = Cx::new(v, options.kept_version.unwrap_or(v), &doc);
    cx.beyond = beyond;
    cx.bodies = std::mem::take(&mut doc.bodies);
    cx.plan(&doc);
    cx.write_all(&doc);
    belongings::settle(&mut cx, &doc);
    let time = options.time.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |t| t.as_secs_f64())
    });
    let objects = std::mem::take(&mut cx.out);
    let bodies: Vec<(u64, Vec<u8>)> = std::mem::take(&mut cx.bodies_out).into_iter().collect();
    let bytes = if v == COMPLETE {
        let header = cx.header_r2000(&doc, time, &objects);
        crate::write::assemble_r2000(
            crate::write::header_r2000(&header),
            &cx.classes,
            &objects,
            (header.day, header.ms),
            doc.metric(),
        )
    } else {
        let header = cx.header_r2000(&doc, time, &objects);
        let vars = crate::write::header_vars(&header, v);
        let date = (header.day, header.ms);
        if v == Version::R2007 {
            crate::r2007::assemble(vars, &cx.classes, &objects, date, doc.metric(), header.seed)
        } else {
            let content = crate::write::Content {
                classes: &cx.classes,
                objects: &objects,
                bodies: &bodies,
            };
            crate::write::assemble_r2004(v, vars, &content, date, doc.metric(), header.seed)
        }
    };
    Ok(Written {
        version: v,
        bytes,
        objects: objects.len(),
        left_out: cx.left_out,
        warnings: cx.warnings,
    })
}

// --- Records ----------------------------------------------------------------------

/// An object kept as stored: its type, its handle stream's size in bits
/// (R2010 on) and its bytes from its type on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stored {
    /// The version its bytes are of, when the group names it (1, a
    /// `$ACADVER`); None: the drawing's ([`Options::kept_version`]).
    pub version: Option<Version>,
    pub type_code: u16,
    pub handle_bits: Option<usize>,
    pub bytes: Vec<u8>,
}

/// One record of DXF's groups (an entity, an object, a table entry).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rec {
    /// Its type, upper case.
    pub kind: String,
    pub handle: u64,
    /// Its owner (the 330 before its first subclass).
    pub owner: u64,
    pub reactors: Vec<u64>,
    /// Its extension dictionary, 0 for none.
    pub xdic: u64,
    /// Its own groups (its subclasses', 100 markers included), without
    /// the head's and the applications' groups.
    pub body: Vec<(i32, String)>,
    /// Its extended data (1001 on).
    pub xdata: Vec<(i32, String)>,
    /// Its bytes as stored, when it was kept so.
    pub stored: Option<Stored>,
}

/// A hexadecimal handle (0 for none or what does not read).
pub(crate) fn hex_handle(s: &str) -> u64 {
    u64::from_str_radix(s.trim(), 16).unwrap_or(0)
}

/// Bytes of DXF's binary chunks.
pub(crate) fn unhex(s: &str) -> Vec<u8> {
    let s = s.trim().as_bytes();
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    s.as_chunks::<2>()
        .0
        .iter()
        .filter_map(|[a, b]| Some(digit(*a)? << 4 | digit(*b)?))
        .collect()
}

impl Rec {
    fn parse(kind: &str, pairs: &[Pair]) -> Rec {
        let mut rec = Rec {
            kind: kind.trim().to_ascii_uppercase(),
            ..Rec::default()
        };
        let mut subclass = false;
        let mut handle = false;
        let mut owner = false;
        let mut i = 0;
        while i < pairs.len() {
            let p = &pairs[i];
            i += 1;
            if !rec.xdata.is_empty() || p.code >= 1000 {
                rec.xdata.push((p.code, p.value.clone()));
                continue;
            }
            if p.code == 102 && p.value.trim().starts_with('{') {
                let name = p.value.trim()[1..].trim().to_ascii_uppercase();
                let mut inner: Vec<(i32, String)> = Vec::new();
                while i < pairs.len() && !(pairs[i].code == 102 && pairs[i].value.trim() == "}") {
                    inner.push((pairs[i].code, pairs[i].value.clone()));
                    i += 1;
                }
                i += 1;
                match name.as_str() {
                    "ACAD_REACTORS" => {
                        rec.reactors = inner
                            .iter()
                            .filter(|g| g.0 == 330)
                            .map(|g| hex_handle(&g.1))
                            .filter(|h| *h != 0)
                            .collect();
                    }
                    "ACAD_XDICTIONARY" => {
                        if let Some(g) = inner.iter().find(|g| g.0 == 360) {
                            rec.xdic = hex_handle(&g.1);
                        }
                    }
                    "MITCAD_DWG" => {
                        let mut version = None;
                        let mut type_code = None;
                        let mut handle_bits = None;
                        let mut bytes = Vec::new();
                        for (code, value) in &inner {
                            match code {
                                1 => {
                                    version = Version::from_id(&value.trim().to_ascii_uppercase());
                                }
                                70 => type_code = value.trim().parse::<u16>().ok(),
                                90 => handle_bits = value.trim().parse::<usize>().ok(),
                                310 => bytes.extend(unhex(value)),
                                _ => {}
                            }
                        }
                        if let Some(type_code) = type_code
                            && !bytes.is_empty()
                        {
                            rec.stored = Some(Stored {
                                version,
                                type_code,
                                handle_bits,
                                bytes,
                            });
                        }
                    }
                    // Other applications' groups: the format has no place
                    // for them but extended data.
                    _ => {}
                }
                continue;
            }
            if (p.code == 5 || p.code == 105) && !handle && !subclass {
                rec.handle = hex_handle(&p.value);
                handle = true;
                continue;
            }
            if p.code == 330 && !owner && !subclass {
                rec.owner = hex_handle(&p.value);
                owner = true;
                continue;
            }
            if p.code == 100 {
                subclass = true;
            }
            rec.body.push((p.code, p.value.clone()));
        }
        rec
    }

    pub fn g(&self) -> Gs<'_> {
        Gs(&self.body)
    }
}

/// Groups and what is read from them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Gs<'a>(pub &'a [(i32, String)]);

impl<'a> Gs<'a> {
    /// The groups of a subclass: after its marker, to the next one; none
    /// when it has no such subclass.
    pub fn sub(&self, marker: &str) -> Gs<'a> {
        let Some(start) = self
            .0
            .iter()
            .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case(marker))
        else {
            return Gs(&[]);
        };
        let rest = &self.0[start + 1..];
        let end = rest.iter().position(|g| g.0 == 100).unwrap_or(rest.len());
        Gs(&rest[..end])
    }

    /// The groups after a subclass's marker, to the end (its subclasses
    /// after it too).
    pub fn after(&self, marker: &str) -> Gs<'a> {
        match self
            .0
            .iter()
            .position(|g| g.0 == 100 && g.1.trim().eq_ignore_ascii_case(marker))
        {
            Some(start) => Gs(&self.0[start + 1..]),
            None => Gs(&[]),
        }
    }

    pub fn has(&self, code: i32) -> bool {
        self.0.iter().any(|g| g.0 == code)
    }

    pub fn s(&self, code: i32) -> Option<&'a str> {
        self.0.iter().find(|g| g.0 == code).map(|g| g.1.as_str())
    }

    /// A text (the value as it is), empty when it is not there.
    pub fn text(&self, code: i32) -> String {
        self.s(code).unwrap_or_default().to_string()
    }

    pub fn f(&self, code: i32) -> Option<f64> {
        self.s(code)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|x| x.is_finite())
    }

    pub fn fd(&self, code: i32, default: f64) -> f64 {
        self.f(code).unwrap_or(default)
    }

    /// An angle given in degrees, in radians.
    pub fn deg(&self, code: i32) -> f64 {
        self.fd(code, 0.0).to_radians()
    }

    pub fn i(&self, code: i32) -> Option<i64> {
        self.s(code).and_then(|v| {
            let v = v.trim();
            v.parse::<i64>().ok().or_else(|| {
                v.parse::<f64>()
                    .ok()
                    .filter(|x| x.fract() == 0.0 && x.is_finite())
                    .map(|x| x as i64)
            })
        })
    }

    pub fn id(&self, code: i32, default: i64) -> i64 {
        self.i(code).unwrap_or(default)
    }

    /// A handle (0 for none).
    pub fn h(&self, code: i32) -> u64 {
        self.s(code).map_or(0, hex_handle)
    }

    pub fn p2(&self, code: i32) -> [f64; 2] {
        [self.fd(code, 0.0), self.fd(code + 10, 0.0)]
    }

    pub fn p3(&self, code: i32) -> [f64; 3] {
        self.p3_or(code, [0.0; 3])
    }

    pub fn p3_or(&self, code: i32, default: [f64; 3]) -> [f64; 3] {
        if !self.has(code) && !self.has(code + 10) && !self.has(code + 20) {
            return default;
        }
        [
            self.fd(code, 0.0),
            self.fd(code + 10, 0.0),
            self.fd(code + 20, 0.0),
        ]
    }

    /// The extrusion direction (210), the drawing's own by default.
    pub fn extrusion(&self) -> [f64; 3] {
        self.p3_or(210, [0.0, 0.0, 1.0])
    }

    /// Every value of a code, in order.
    pub fn all(&self, code: i32) -> Vec<&'a str> {
        self.0
            .iter()
            .filter(|g| g.0 == code)
            .map(|g| g.1.as_str())
            .collect()
    }

    pub fn allf(&self, code: i32) -> Vec<f64> {
        self.all(code)
            .into_iter()
            .map(|v| v.trim().parse::<f64>().unwrap_or(0.0))
            .collect()
    }

    /// Points as runs of `code`, `code + 10` (and `code + 20` when `three`)
    /// in order: each starts at its `code`.
    pub fn points(&self, code: i32, three: bool) -> Vec<[f64; 3]> {
        let mut out: Vec<[f64; 3]> = Vec::new();
        for (c, value) in self.0 {
            let x = value.trim().parse::<f64>().unwrap_or(0.0);
            if *c == code {
                out.push([x, 0.0, 0.0]);
            } else if *c == code + 10 {
                if let Some(p) = out.last_mut() {
                    p[1] = x;
                }
            } else if three
                && *c == code + 20
                && let Some(p) = out.last_mut()
            {
                p[2] = x;
            }
        }
        out
    }
}

// --- The document ----------------------------------------------------------------

/// A table: its name, its control's handle, its entries.
#[derive(Clone, Debug, Default)]
pub(crate) struct Table {
    pub name: String,
    pub handle: u64,
    /// Its control's reactors and extension dictionary (0 for none), as
    /// its head names them (mitcad#5323: the LAYER table's extension
    /// dictionary holds the saved layer states).
    pub reactors: Vec<u64>,
    pub xdic: u64,
    pub entries: Vec<Rec>,
}

/// An entity with what follows it (a reference's attributes, a
/// polyline's vertices) and their end.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ent {
    pub rec: Rec,
    pub followers: Vec<Rec>,
    pub seqend: Option<Rec>,
}

/// A block: its `BLOCK` and `ENDBLK` and its entities.
#[derive(Clone, Debug, Default)]
pub(crate) struct Block {
    pub begin: Rec,
    pub end: Rec,
    pub entities: Vec<Ent>,
}

/// A drawing's DXF groups by section.
#[derive(Clone, Debug, Default)]
pub(crate) struct Doc {
    /// The header's variables by upper-case name.
    pub vars: HashMap<String, Vec<(i32, String)>>,
    /// The classes, as DXF's `CLASS` records give them.
    pub classes: Vec<Class>,
    pub tables: Vec<Table>,
    pub blocks: Vec<Block>,
    pub entities: Vec<Ent>,
    pub objects: Vec<Rec>,
    /// The bodies of the data section (`ACDSDATA`, R2013 on), by their
    /// entities' handles.
    pub bodies: BTreeMap<u64, Vec<u8>>,
}

/// Groups an entity list's followers with their entities.
fn group_entities(recs: Vec<Rec>) -> Vec<Ent> {
    let mut out: Vec<Ent> = Vec::new();
    let mut open = false;
    for rec in recs {
        match rec.kind.as_str() {
            "ATTRIB" | "VERTEX" if open => {
                if let Some(e) = out.last_mut() {
                    e.followers.push(rec);
                }
            }
            "SEQEND" if open => {
                if let Some(e) = out.last_mut() {
                    e.seqend = Some(rec);
                }
                open = false;
            }
            "SEQEND" | "ATTRIB" | "VERTEX" => {}
            _ => {
                open = rec.kind == "POLYLINE" || (rec.kind == "INSERT" && rec.g().id(66, 0) == 1);
                out.push(Ent {
                    rec,
                    followers: Vec::new(),
                    seqend: None,
                });
            }
        }
    }
    out
}

impl Doc {
    fn parse(pairs: &[Pair]) -> Result<Doc, DwgError> {
        let secs = sections(pairs);
        if secs.is_empty() {
            return Err(DwgError::Corrupt("the groups have no sections".to_string()));
        }
        let mut doc = Doc::default();
        for sec in secs {
            match sec.name.as_str() {
                "HEADER" => {
                    let mut name: Option<String> = None;
                    for p in sec.pairs {
                        if p.code == 9 {
                            let n = p.value.trim().to_ascii_uppercase();
                            doc.vars.entry(n.clone()).or_default();
                            name = Some(n);
                        } else if let Some(n) = &name {
                            doc.vars
                                .entry(n.clone())
                                .or_default()
                                .push((p.code, p.value.clone()));
                        }
                    }
                }
                "CLASSES" => {
                    for r in records(sec.pairs) {
                        if r.kind != "CLASS" {
                            continue;
                        }
                        let rec = Rec::parse(&r.kind, r.pairs);
                        let g = rec.g();
                        let name = g.text(1).trim().to_string();
                        if name.is_empty() {
                            continue;
                        }
                        doc.classes.push(Class {
                            number: 500 + doc.classes.len() as u16,
                            flags: g.id(90, 0) as u16,
                            app_name: g.text(3),
                            cpp_name: g.text(2),
                            dxf_name: name,
                            entity: g.id(281, 0) != 0,
                        });
                    }
                }
                "TABLES" => {
                    for r in records(sec.pairs) {
                        match r.kind.as_str() {
                            "TABLE" => {
                                let rec = Rec::parse(&r.kind, r.pairs);
                                doc.tables.push(Table {
                                    name: rec.g().text(2).trim().to_ascii_uppercase(),
                                    handle: rec.handle,
                                    reactors: rec.reactors.clone(),
                                    xdic: rec.xdic,
                                    entries: Vec::new(),
                                });
                            }
                            "ENDTAB" => {}
                            kind => {
                                if let Some(t) = doc.tables.last_mut() {
                                    t.entries.push(Rec::parse(kind, r.pairs));
                                }
                            }
                        }
                    }
                }
                "BLOCKS" => {
                    let mut begin: Option<Rec> = None;
                    let mut inside: Vec<Rec> = Vec::new();
                    for r in records(sec.pairs) {
                        let rec = Rec::parse(&r.kind, r.pairs);
                        match rec.kind.as_str() {
                            "BLOCK" => {
                                begin = Some(rec);
                                inside.clear();
                            }
                            "ENDBLK" => {
                                if let Some(b) = begin.take() {
                                    doc.blocks.push(Block {
                                        begin: b,
                                        end: rec,
                                        entities: group_entities(std::mem::take(&mut inside)),
                                    });
                                }
                            }
                            _ => inside.push(rec),
                        }
                    }
                }
                "ENTITIES" => {
                    let recs: Vec<Rec> = records(sec.pairs)
                        .into_iter()
                        .map(|r| Rec::parse(&r.kind, r.pairs))
                        .collect();
                    doc.entities = group_entities(recs);
                }
                "OBJECTS" => {
                    doc.objects = records(sec.pairs)
                        .into_iter()
                        .map(|r| Rec::parse(&r.kind, r.pairs))
                        .collect();
                }
                // Each record's entity (320) and its body's bytes (310).
                "ACDSDATA" => {
                    for r in records(sec.pairs) {
                        if r.kind != "ACDSRECORD" {
                            continue;
                        }
                        let owner = r
                            .pairs
                            .iter()
                            .find(|p| p.code == 320)
                            .map_or(0, |p| hex_handle(&p.value));
                        let body: Vec<u8> = r
                            .pairs
                            .iter()
                            .filter(|p| p.code == 310)
                            .flat_map(|p| unhex(&p.value))
                            .collect();
                        if owner != 0 && crate::solid::is_binary(&body) {
                            doc.bodies.insert(owner, body);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(doc)
    }

    pub fn var(&self, name: &str) -> Gs<'_> {
        Gs(self.vars.get(name).map_or(&[], |v| v.as_slice()))
    }

    pub fn var_int(&self, name: &str, code: i32) -> Option<i64> {
        self.var(name).i(code)
    }

    pub fn var_p3(&self, name: &str) -> Option<[f64; 3]> {
        let g = self.var(name);
        g.has(10).then(|| g.p3(10))
    }

    /// The drawing's measurement: metric unless `$MEASUREMENT` says
    /// imperial, or its units are inches or feet.
    pub fn metric(&self) -> bool {
        match self.var_int("$MEASUREMENT", 70) {
            Some(m) => m != 0,
            None => !matches!(self.var_int("$INSUNITS", 70), Some(1 | 2)),
        }
    }

    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|t| t.name == name)
    }
}

// --- Writing -----------------------------------------------------------------------

/// The table names in the order their controls are written, with their
/// control's and entries' object types.
pub(crate) const TABLES: [(&str, u16, u16); 10] = [
    ("BLOCK_RECORD", 0x30, 0x31),
    ("LAYER", 0x32, 0x33),
    ("STYLE", 0x34, 0x35),
    ("LTYPE", 0x38, 0x39),
    ("VIEW", 0x3C, 0x3D),
    ("UCS", 0x3E, 0x3F),
    ("VPORT", 0x40, 0x41),
    ("APPID", 0x42, 0x43),
    ("DIMSTYLE", 0x44, 0x45),
    ("VP_ENT_HDR", 0x46, 0x47),
];

/// The classes the writer adds when the groups list none for a type
/// without a fixed one: their C++ names and whether they are entities.
fn known_class(kind: &str) -> Option<(&'static str, bool)> {
    Some(match kind {
        "IMAGE" => ("AcDbRasterImage", true),
        "WIPEOUT" => ("AcDbWipeout", true),
        "ARC_DIMENSION" => ("AcDbArcDimension", true),
        "IMAGEDEF" => ("AcDbRasterImageDef", false),
        "SCALE" => ("AcDbScale", false),
        "ACDBDICTIONARYWDFLT" => ("AcDbDictionaryWithDefault", false),
        "ACDBPLACEHOLDER" => ("AcDbPlaceHolder", false),
        "DICTIONARYVAR" => ("AcDbDictionaryVar", false),
        "LAYOUT" => ("AcDbLayout", false),
        "SPATIAL_FILTER" => ("AcDbSpatialFilter", false),
        // Tables, their styles, fields and the field list (mitcad#4877).
        "ACAD_TABLE" => ("AcDbTable", true),
        "TABLESTYLE" => ("AcDbTableStyle", false),
        "FIELD" => ("AcDbField", false),
        "FIELDLIST" => ("AcDbFieldList", false),
        // Multileaders, their styles and context data (mitcad#4877).
        "MULTILEADER" => ("AcDbMLeader", true),
        "MLEADERSTYLE" => ("AcDbMLeaderStyle", false),
        "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS" => ("AcDbMLeaderObjectContextData", false),
        // mitcad#4877: image definition reactors, annotative context data.
        "IMAGEDEF_REACTOR" => ("AcDbRasterImageDefReactor", false),
        // mitcad#6406.
        "SORTENTSTABLE" => ("AcDbSortentsTable", false),
        "RASTERVARIABLES" => ("AcDbRasterVariables", false),
        "PLOTSETTINGS" => ("AcDbPlotSettings", false),
        k => crate::to_dxf::context::KINDS
            .iter()
            .find(|(name, _)| *name == k)
            .map(|(_, cpp)| (*cpp, false))?,
    })
}

/// The fixed object types of the kinds written.
fn fixed_code(kind: &str) -> Option<u16> {
    Some(match kind {
        "TEXT" => 1,
        "ATTRIB" => 2,
        "ATTDEF" => 3,
        "BLOCK" => 4,
        "ENDBLK" => 5,
        "SEQEND" => 6,
        "INSERT" => 7,
        "MINSERT" => 8,
        "VERTEX" => 0x0A,
        "POLYLINE" => 0x0F,
        "ARC" => 0x11,
        "CIRCLE" => 0x12,
        "LINE" => 0x13,
        "DIMENSION" => 0x15,
        "POINT" => 0x1B,
        "SOLID" => 0x1F,
        "TRACE" => 0x20,
        "VIEWPORT" => 0x22,
        "ELLIPSE" => 0x23,
        "SPLINE" => 0x24,
        "RAY" => 0x28,
        "XLINE" => 0x29,
        "DICTIONARY" => 0x2A,
        "MTEXT" => 0x2C,
        "LEADER" => 0x2D,
        "TOLERANCE" => 0x2E,
        "MLINE" => 0x2F,
        "GROUP" => 0x48,
        "MLINESTYLE" => 0x49,
        "LWPOLYLINE" => 0x4D,
        "HATCH" => 0x4E,
        "XRECORD" => 0x4F,
        // Also with a class listed: a strict reader takes a layout of its
        // class's number as of the wrong type.
        "LAYOUT" => 0x52,
        // As every drawing read has it, its class listed too (mitcad#6406).
        "ACDBPLACEHOLDER" => 0x50,
        // mitcad#4877.
        "REGION" => 0x25,
        _ => return None,
    })
}

/// Records of the `OBJECTS` section with their places in it.
type Numbered<'a> = Vec<(usize, &'a Rec)>;

/// Where an entity is: its space or owner, and the entities before and
/// after it (R2000's links).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    /// 0 owned by `owner`, 1 the paper space, 2 the model space.
    pub mode: u8,
    pub owner: u64,
    pub prev: u64,
    pub next: u64,
}

/// What the writing keeps.
pub(crate) struct Cx {
    pub v: Version,
    /// The version of the objects kept as stored.
    pub kept_version: Version,
    /// What is written beyond a drawing's file (the layouts' tests).
    pub beyond: Beyond,
    pub classes: Vec<Class>,
    /// Names of table entries by table, upper case, to their handles.
    pub names: HashMap<&'static str, HashMap<String, u64>>,
    /// The objects written, by handle.
    pub out: BTreeMap<u64, Vec<u8>>,
    pub left_out: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
    /// The next free handle.
    pub seed: u64,
    /// The controls' handles, by table.
    pub controls: HashMap<&'static str, u64>,
    /// The model space's and the active paper space's block records.
    pub model: u64,
    pub paper: u64,
    /// Each block record's block (its index in the blocks), by handle.
    pub block_of: HashMap<u64, usize>,
    /// Block records' entities in order, by record (the spaces' from the
    /// `ENTITIES` section).
    pub owned: HashMap<u64, Vec<u64>>,
    /// Where the entities written are that name other objects in their own
    /// data, by handle: [`belongings`] writes one again when the file does
    /// not have what it names.
    pub places: HashMap<u64, Place>,
    /// Handles given to records without one, by (section, index).
    pub given: HashMap<(u8, usize, usize), u64>,
    /// The standard line types (ByLayer, ByBlock, Continuous) made when the
    /// groups lack them.
    pub made_linetypes: Vec<(String, u64)>,
    /// The applications made when the groups lack them (`ACAD_MLEADERVER`
    /// for the multileaders and their styles of R2007,
    /// [`mleader::NEW_FORMAT_APP`]).
    pub made_appids: Vec<(String, u64)>,
    /// The line types in their control's list (a multiline style's lines
    /// name theirs by its index there before R2018).
    pub linetype_order: Vec<u64>,
    /// The multiline styles by upper-case name.
    pub mline_styles: HashMap<String, u64>,
    /// The viewports of each block record, in its entities' order: a
    /// layout of R2004 on lists those of its block.
    pub viewports: HashMap<u64, Vec<u64>>,
    /// The handles of the groups' `OBJECTS` (a table cell's field is among
    /// them, mitcad#6406).
    pub objects: HashSet<u64>,
    /// The bodies of the groups' data section, by their entities'
    /// handles, and those of the entities written, for the file's data
    /// storage (R2013 on).
    pub bodies: BTreeMap<u64, Vec<u8>>,
    pub bodies_out: BTreeMap<u64, Vec<u8>>,
}

impl Cx {
    fn new(v: Version, kept_version: Version, doc: &Doc) -> Cx {
        let mut classes = doc.classes.clone();
        let have: HashSet<String> = classes
            .iter()
            .map(|c| c.dxf_name.to_ascii_uppercase())
            .collect();
        // The kinds of the groups that need a class the groups do not list.
        let mut kinds: Vec<String> = Vec::new();
        let mut note = |kind: &str| {
            let k = kind.to_ascii_uppercase();
            if known_class(&k).is_some() && !have.contains(&k) && !kinds.contains(&k) {
                kinds.push(k);
            }
        };
        for b in &doc.blocks {
            for e in &b.entities {
                note(&e.rec.kind);
            }
        }
        for e in &doc.entities {
            note(&e.rec.kind);
        }
        for o in &doc.objects {
            note(&o.kind);
        }
        for kind in kinds {
            if let Some((cpp, entity)) = known_class(&kind) {
                classes.push(Class {
                    number: 500 + classes.len() as u16,
                    flags: 0,
                    app_name: "ObjectDBX Classes".to_string(),
                    cpp_name: cpp.to_string(),
                    dxf_name: kind,
                    entity,
                });
            }
        }
        let mut max = 0u64;
        let mut see = |h: u64| {
            if h != 0 {
                max = max.max(h);
            }
        };
        for t in &doc.tables {
            see(t.handle);
            for e in &t.entries {
                see(e.handle);
            }
        }
        for b in &doc.blocks {
            see(b.begin.handle);
            see(b.end.handle);
            for e in &b.entities {
                see(e.rec.handle);
                e.followers.iter().for_each(|f| see(f.handle));
                if let Some(s) = &e.seqend {
                    see(s.handle);
                }
            }
        }
        for e in &doc.entities {
            see(e.rec.handle);
            e.followers.iter().for_each(|f| see(f.handle));
            if let Some(s) = &e.seqend {
                see(s.handle);
            }
        }
        for o in &doc.objects {
            see(o.handle);
        }
        let seed = doc.var("$HANDSEED").s(5).map_or(0, hex_handle).max(max + 1);
        Cx {
            v,
            kept_version,
            beyond: Beyond::default(),
            classes,
            names: HashMap::new(),
            out: BTreeMap::new(),
            left_out: BTreeMap::new(),
            warnings: Vec::new(),
            seed,
            controls: HashMap::new(),
            model: 0,
            paper: 0,
            block_of: HashMap::new(),
            owned: HashMap::new(),
            places: HashMap::new(),
            given: HashMap::new(),
            made_linetypes: Vec::new(),
            made_appids: Vec::new(),
            linetype_order: Vec::new(),
            mline_styles: HashMap::new(),
            viewports: HashMap::new(),
            objects: doc.objects.iter().map(|o| o.handle).collect(),
            bodies: BTreeMap::new(),
            bodies_out: BTreeMap::new(),
        }
    }

    /// A multiline style's handle by name, else the standard one's.
    pub fn mline_style(&self, name: &str) -> u64 {
        let get = |n: &str| {
            self.mline_styles
                .get(&n.trim().to_ascii_uppercase())
                .copied()
        };
        get(name).or_else(|| get("Standard")).unwrap_or(0)
    }

    /// A new handle.
    pub fn handle(&mut self) -> u64 {
        let h = self.seed;
        self.seed += 1;
        h
    }

    /// Counts what is left out, with why (said once per kind).
    pub fn leave(&mut self, kind: &str, why: &str) {
        *self.left_out.entry(kind.to_string()).or_default() += 1;
        let first = format!("{kind} left out: ");
        if !why.is_empty() && !self.warnings.iter().any(|w| w.starts_with(&first)) {
            self.warnings.push(format!("{first}{why}"));
        }
    }

    /// Whether a kind is left out of the file as [`refused`].
    pub fn refuses(&self, kind: &str) -> bool {
        let written = match kind {
            "ACAD_TABLE" => self.beyond.tables,
            _ => self.beyond.multileaders,
        };
        refused(kind, self.v) && !written
    }

    /// An object's type: its fixed one, else its class's number.
    pub fn type_code(&self, kind: &str) -> Option<u16> {
        let upper = kind.to_ascii_uppercase();
        if let Some(c) = self
            .classes
            .iter()
            .find(|c| c.dxf_name.eq_ignore_ascii_case(&upper))
            .filter(|_| {
                fixed_code(&upper).is_none()
                    || matches!(upper.as_str(), "LWPOLYLINE" | "HATCH" | "XRECORD")
            })
        {
            return Some(c.number);
        }
        fixed_code(&upper)
    }

    /// The handle of a table entry by name (0 when there is none).
    pub fn name(&self, table: &str, name: &str) -> u64 {
        self.names
            .get(table)
            .and_then(|m| m.get(&name.trim().to_ascii_uppercase()))
            .copied()
            .unwrap_or(0)
    }

    /// A record's handle, or the one given to it.
    pub fn handle_of(&mut self, rec: &Rec, key: (u8, usize, usize)) -> u64 {
        if rec.handle != 0 {
            return rec.handle;
        }
        if let Some(h) = self.given.get(&key) {
            return *h;
        }
        let h = self.handle();
        self.given.insert(key, h);
        h
    }

    /// The handle of the `OBJECTS` section's record at `k`.
    pub fn object_handle(&mut self, rec: &Rec, k: usize) -> u64 {
        self.handle_of(rec, (6, k, 0))
    }

    /// Plans the handles, names and ownership before anything is written.
    fn plan(&mut self, doc: &Doc) {
        // The tables' controls and their entries' names.
        for (name, _, _) in TABLES {
            let control = match doc.table(name).map(|t| t.handle).filter(|h| *h != 0) {
                Some(h) => h,
                None => self.handle(),
            };
            self.controls.insert(name, control);
            let mut map = HashMap::new();
            if let Some(t) = doc.table(name) {
                for (k, e) in t.entries.iter().enumerate() {
                    let h = self.handle_of(
                        e,
                        (0, TABLES.iter().position(|t| t.0 == name).unwrap_or(0), k),
                    );
                    let entry = e.g().text(2);
                    map.entry(entry.trim().to_ascii_uppercase()).or_insert(h);
                }
            }
            self.names.insert(name, map);
        }
        // The standard line types the header names.
        for lt in ["ByLayer", "ByBlock", "Continuous"] {
            if self.name("LTYPE", lt) == 0 {
                let h = self.handle();
                self.made_linetypes.push((lt.to_string(), h));
                self.names
                    .entry("LTYPE")
                    .or_default()
                    .insert(lt.to_ascii_uppercase(), h);
            }
        }
        // The blocks: each record's block, the spaces.
        for (k, b) in doc.blocks.iter().enumerate() {
            let name = b.begin.g().text(2);
            let record = match self.name("BLOCK_RECORD", &name) {
                0 => b.begin.owner,
                h => h,
            };
            if record != 0 {
                self.block_of.insert(record, k);
            }
        }
        // The application whose extended data marks a multileader and its
        // style of R2007 as laid out in the new format.
        let blocks = doc.blocks.iter().flat_map(|b| &b.entities);
        if mleader::needs_new_format_app(self.v)
            && (doc.objects.iter().any(|o| o.kind == "MLEADERSTYLE")
                || doc
                    .entities
                    .iter()
                    .chain(blocks)
                    .any(|e| e.rec.kind == "MULTILEADER"))
            && self.name("APPID", mleader::NEW_FORMAT_APP) == 0
        {
            let h = self.handle();
            let app = mleader::NEW_FORMAT_APP;
            self.made_appids.push((app.to_string(), h));
            self.names
                .entry("APPID")
                .or_default()
                .insert(app.to_string(), h);
        }
        for o in doc.objects.iter().filter(|o| o.kind == "MLINESTYLE") {
            let name = o.g().text(2).trim().to_ascii_uppercase();
            self.mline_styles.entry(name).or_insert(o.handle);
        }
        self.model = self.name("BLOCK_RECORD", "*Model_Space");
        self.paper = self.name("BLOCK_RECORD", "*Paper_Space");
        // Each block's entities, and the spaces' from ENTITIES.
        for (k, b) in doc.blocks.iter().enumerate() {
            let Some(record) = self
                .block_of
                .iter()
                .find(|(_, i)| **i == k)
                .map(|(r, _)| *r)
            else {
                continue;
            };
            let mut list = Vec::new();
            for (j, e) in b.entities.iter().enumerate() {
                let h = self.handle_of(&e.rec, (1, k, j));
                if entities::supported(self, &e.rec, h) {
                    list.push(h);
                    if e.rec.kind == "VIEWPORT" {
                        self.viewports.entry(record).or_default().push(h);
                    }
                }
            }
            self.owned.entry(record).or_default().extend(list);
        }
        for (j, e) in doc.entities.iter().enumerate() {
            let h = self.handle_of(&e.rec, (2, 0, j));
            if entities::supported(self, &e.rec, h) {
                let space = self.space_of(&e.rec);
                self.owned.entry(space).or_default().push(h);
                if e.rec.kind == "VIEWPORT" {
                    self.viewports.entry(space).or_default().push(h);
                }
            }
        }
    }

    /// The block record of an entity of the `ENTITIES` section: its owner
    /// when that is a block record, else its space by its 67.
    pub fn space_of(&self, rec: &Rec) -> u64 {
        if rec.owner != 0 && self.block_of.contains_key(&rec.owner) {
            return rec.owner;
        }
        if rec.g().sub("AcDbEntity").id(67, rec.g().id(67, 0)) == 1 {
            self.paper
        } else {
            self.model
        }
    }

    /// Writes an object.
    pub fn put(&mut self, w: ObjectWriter) {
        self.out.insert(w.handle, w.finish(false));
    }

    fn write_all(&mut self, doc: &Doc) {
        tables::write(self, doc);
        // The blocks and their entities.
        for (k, b) in doc.blocks.iter().enumerate() {
            let Some(record) = self
                .block_of
                .iter()
                .find(|(_, i)| **i == k)
                .map(|(r, _)| *r)
            else {
                self.leave("BLOCK", "a block without its block record");
                continue;
            };
            let mode = if record == self.model {
                2
            } else if record == self.paper {
                1
            } else {
                0
            };
            entities::block_ends(self, b, record, k);
            let handles = self.owned.get(&record).cloned().unwrap_or_default();
            // The spaces' entities come from ENTITIES; a space's block
            // has none of its own there.
            let list: Vec<(usize, &Ent)> = b.entities.iter().enumerate().collect();
            self.write_list(&list, &handles, mode, record, |j| (1, k, j));
        }
        // The model space and the active paper space, and any other block
        // an entity beside theirs names as its owner: its record lists the
        // entity (mitcad#6551).
        let mut spaces = vec![self.model, self.paper];
        for e in &doc.entities {
            let space = self.space_of(&e.rec);
            if !spaces.contains(&space) {
                spaces.push(space);
            }
        }
        for space in spaces {
            if space == 0 {
                continue;
            }
            let list: Vec<(usize, &Ent)> = doc
                .entities
                .iter()
                .enumerate()
                .filter(|(_, e)| self.space_of(&e.rec) == space)
                .collect();
            if list.is_empty() {
                continue;
            }
            let handles = self.owned.get(&space).cloned().unwrap_or_default();
            let mode = if space == self.model {
                2
            } else if space == self.paper {
                1
            } else {
                0
            };
            self.write_list(&list, &handles, mode, space, |j| (2, 0, j));
        }
        // Those that name others only where the file has them come last
        // (mitcad#6406).
        let (last, first): (Numbered, Numbered) = doc
            .objects
            .iter()
            .enumerate()
            .partition(|(_, o)| matches!(o.kind.as_str(), "SORTENTSTABLE" | "PLOTSETTINGS"));
        for (k, o) in first.into_iter().chain(last) {
            let handle = self.object_handle(o, k);
            objects::write(self, o, handle);
        }
    }

    /// Writes a list of entities of one owner, linked in the order of the
    /// owner's `handles` (R2000), which has only entities that are written.
    fn write_list(
        &mut self,
        list: &[(usize, &Ent)],
        handles: &[u64],
        mode: u8,
        owner: u64,
        key: impl Fn(usize) -> (u8, usize, usize),
    ) {
        // From R2004 on the spaces' entities name their block record too,
        // as entities of a block do: a strict reader takes a space's
        // entities without it as of the wrong type.
        let mode = if self.v >= Version::R2004 { 0 } else { mode };
        let mut order: HashMap<u64, usize> = HashMap::with_capacity(handles.len());
        for (at, h) in handles.iter().enumerate() {
            order.entry(*h).or_insert(at);
        }
        for (j, e) in list {
            let h = self.handle_of(&e.rec, key(*j));
            // An entity left out (not in the owner's list) links to
            // nothing: it is not written.
            let at = order.get(&h).copied();
            let place = Place {
                mode,
                owner,
                prev: at.and_then(|a| a.checked_sub(1)).map_or(0, |a| handles[a]),
                next: at.and_then(|a| handles.get(a + 1)).copied().unwrap_or(0),
            };
            entities::write(self, e, h, place);
        }
    }

    /// The values of the header, naming only objects of `objects`, those
    /// the file has (mitcad#6548).
    fn header_r2000(&self, doc: &Doc, time: f64, objects: &BTreeMap<u64, Vec<u8>>) -> HeaderR2000 {
        let named = doc
            .objects
            .iter()
            .find(|o| o.kind == "DICTIONARY" && o.owner == 0);
        let there = |h: u64| objects.contains_key(&h);
        let there_or_none = |h: u64| if there(h) { h } else { 0 };
        let entry = |name: &str| -> u64 {
            let Some(root) = named else {
                return 0;
            };
            let g = root.g();
            let mut found = 0;
            let mut it = g.0.iter().peekable();
            while let Some((code, value)) = it.next() {
                if *code == 3
                    && value.trim().eq_ignore_ascii_case(name)
                    && let Some((350 | 360, h)) = it.peek().map(|(c, h)| (*c, h))
                {
                    found = hex_handle(h);
                    break;
                }
            }
            there_or_none(found)
        };
        let var_name = |name: &str, code: i32, table: &str, default: &str| -> u64 {
            let n = doc.var(name).text(code);
            let n = if n.trim().is_empty() {
                default
            } else {
                n.as_str()
            };
            match self.name(table, n) {
                0 => self.name(table, default),
                h => h,
            }
        };
        let mline_style = objects_named(doc, "MLINESTYLE", "Standard", there);
        let (day, ms) = julian(time);
        let mut hash = Fnv::default();
        hash.add(&time.to_le_bytes());
        hash.add(&(objects.len() as u64).to_le_bytes());
        for bytes in objects.values().take(64) {
            hash.add(bytes);
        }
        let a = hash.0;
        hash.add(b"version");
        let b = hash.0;
        hash.add(b"guid");
        let c = hash.0;
        let p2 = |name: &str, default: [f64; 2]| -> [f64; 2] {
            let g = doc.var(name);
            if g.has(10) { g.p2(10) } else { default }
        };
        let extents = match (doc.var_p3("$EXTMIN"), doc.var_p3("$EXTMAX")) {
            (Some(lo), Some(hi)) if lo.iter().zip(&hi).all(|(a, b)| a <= b) => Some((lo, hi)),
            _ => None,
        };
        HeaderR2000 {
            handles: HeaderHandles {
                layer: var_name("$CLAYER", 8, "LAYER", "0"),
                text_style: var_name("$TEXTSTYLE", 7, "STYLE", "Standard"),
                linetype: self.name("LTYPE", "ByLayer"),
                dim_style: var_name("$DIMSTYLE", 2, "DIMSTYLE", "Standard"),
                mline_style,
                controls: TABLES.map(|t| self.controls.get(t.0).copied().unwrap_or(0)),
                groups: entry("ACAD_GROUP"),
                mline_styles: entry("ACAD_MLINESTYLE"),
                named_objects: named.map_or(0, |n| there_or_none(n.handle)),
                layouts: entry("ACAD_LAYOUT"),
                plot_settings: entry("ACAD_PLOTSETTINGS"),
                plot_styles: entry("ACAD_PLOTSTYLENAME"),
                paper: self.paper,
                model: self.model,
                by_layer: self.name("LTYPE", "ByLayer"),
                by_block: self.name("LTYPE", "ByBlock"),
                continuous: self.name("LTYPE", "Continuous"),
                dim_text_style: var_name("$DIMTXSTY", 7, "STYLE", "Standard"),
                materials: entry("ACAD_MATERIAL"),
                colors: entry("ACAD_COLOR"),
                visual_styles: entry("ACAD_VISUALSTYLE"),
            },
            day,
            ms,
            seed: self.seed,
            limits: (p2("$LIMMIN", [0.0, 0.0]), p2("$LIMMAX", [420.0, 297.0])),
            paper_limits: (p2("$PLIMMIN", [0.0, 0.0]), p2("$PLIMMAX", [420.0, 297.0])),
            extents,
            insbase: doc.var_p3("$INSBASE").unwrap_or([0.0; 3]),
            insunits: doc.var_int("$INSUNITS", 70).unwrap_or(0) as i16,
            guid: [guid(a, b), guid(b, c)],
            ltscale: doc.var("$LTSCALE").fd(40, 1.0),
            text_size: doc.var("$TEXTSIZE").fd(40, 2.5),
            // A new drawing's when the file has none (mitcad#5215).
            xclipframe: doc
                .var_int("$XCLIPFRAME", 280)
                .filter(|x| (0..=2).contains(x))
                .map_or(2, |x| x as u8),
            // A polyline's spline fit (mitcad#5320): a new drawing's when
            // the file has none or one out of range.
            splinesegs: doc
                .var_int("$SPLINESEGS", 70)
                .and_then(|n| i16::try_from(n).ok())
                .filter(|n| *n != 0)
                .unwrap_or(8),
            splinetype: doc
                .var_int("$SPLINETYPE", 70)
                .filter(|t| matches!(t, 5 | 6))
                .map_or(6, |t| t as i16),
        }
    }
}

/// The handle of an object of a kind by its name (2), else the first of
/// the kind, of those that are `there`; 0 for none.
fn objects_named(doc: &Doc, kind: &str, name: &str, there: impl Fn(u64) -> bool) -> u64 {
    let of_kind = || {
        doc.objects
            .iter()
            .filter(|o| o.kind == kind && there(o.handle))
    };
    of_kind()
        .find(|o| o.g().text(2).trim().eq_ignore_ascii_case(name))
        .or_else(|| of_kind().next())
        .map_or(0, |o| o.handle)
}

// --- Objects kept as stored ----------------------------------------------------------

/// A stored entity's bytes of R2000 linked to the entities before and
/// after it now (mitcad#4877): the bytes keep the links of the file they
/// came from (or none, its neighbours by handle), which a strict reader
/// takes as a broken chain once other entities are around it (a
/// multileader written as a leader after it). Where its next entity is
/// another now, the links bit is cleared and the two links written after
/// its extension dictionary; the rest of its bits stay as they were.
fn relinked(bytes: &[u8], v: Version, place: Place) -> Result<Vec<u8>, DwgError> {
    let mut r = BitReader::new(bytes, v);
    r.ot()?;
    // Its data's size in bits, from the type: where its handles start.
    let endbit = r.rl()? as usize;
    let own = r.handle(0)?.handle;
    loop {
        let n = r.bs()? as u16 as usize;
        if n == 0 {
            break;
        }
        r.handle(0)?;
        r.bytes(n)?;
    }
    if r.bit()? {
        let n = r.rl()? as usize;
        r.bytes(n)?;
    }
    let mode = r.bb()?;
    let reactors = r.bl()?;
    let links_bit = r.position();
    let no_links = r.bit()?;
    let total = bytes.len() * 8;
    if endbit > total || links_bit >= endbit {
        return Err(DwgError::Corrupt("its data's size is past its end".into()));
    }
    let mut h = BitReader::at(bytes, v, endbit, total);
    if mode == 0 {
        h.handle(own)?;
    }
    for _ in 0..reactors.max(0) {
        h.handle(own)?;
    }
    // Its extension dictionary (always there before R2004).
    h.handle(own)?;
    let links_at = h.position();
    // The next entity as its bytes have it (without links, the next
    // handle): where it agrees, the bytes stay as they were.
    let next = if no_links {
        own + 1
    } else {
        h.handle(own)?;
        h.handle(own)?.handle
    };
    if next == place.next {
        return Ok(bytes.to_vec());
    }
    let after = h.position();
    // Its handles end at the last whole one before the padding.
    let mut end = after;
    while h.remaining() >= 8 && h.handle(own).is_ok() {
        end = h.position();
    }
    let mut w = BitWriter::new(v);
    let mut src = BitReader::new(bytes, v);
    for at in 0..links_at {
        let b = src.bit()?;
        w.bit(b && at != links_bit);
    }
    w.handle(4, place.prev);
    w.handle(4, place.next);
    src.set_position(after);
    for _ in after..end {
        w.bit(src.bit()?);
    }
    w.align();
    Ok(w.data)
}

/// An object kept as stored, written back as it was: its size, (R2010 on)
/// its handle stream's size, its bytes and their CRC; under the type its
/// class now has (`code`), and refused when its handle is not `handle`.
pub(crate) fn stored_object(
    st: &Stored,
    v: Version,
    handle: u64,
    code: Option<u16>,
) -> Result<Vec<u8>, DwgError> {
    let mut r = BitReader::new(&st.bytes, v);
    let type_code = r.ot()?;
    let after_type = r.position();
    let rl = if (Version::R2000..=Version::R2007).contains(&v) {
        Some(r.rl()?)
    } else {
        None
    };
    let own = r.handle(0)?;
    if own.handle != handle {
        return Err(DwgError::Corrupt(format!(
            "its bytes are of the handle {:X}",
            own.handle
        )));
    }
    let (bytes, handle_bits) = match code.filter(|c| *c != type_code) {
        None => (st.bytes.clone(), st.handle_bits),
        Some(code) => {
            // Its type again, the rest of its bits as they were.
            let mut w = BitWriter::new(v);
            w.ot(code);
            let shift = w.len as i64 - after_type as i64;
            let mut from = after_type;
            if let Some(rl) = rl {
                w.rl((i64::from(rl) + shift).max(0) as u32);
                from += 32;
            }
            let total = st.bytes.len() * 8;
            let mut src = BitReader::new(&st.bytes, v);
            src.set_position(from);
            let endbit = st.handle_bits.map(|h| total.saturating_sub(h));
            let mut handle_start = None;
            let mut at = from;
            while at < total {
                if Some(at) == endbit {
                    handle_start = Some(w.len);
                }
                w.bit(src.bit()?);
                at += 1;
            }
            // The handle stream ended the data: its bits but the padding.
            w.align();
            let bits = handle_start.map(|s| w.len - s);
            (w.data, bits.or(st.handle_bits))
        }
    };
    let mut out = Vec::with_capacity(bytes.len() + 8);
    write_modular_short(&mut out, bytes.len() as u64);
    if v >= Version::R2010 {
        write_modular_char(&mut out, handle_bits.unwrap_or(0) as u64);
    }
    out.extend_from_slice(&bytes);
    let crc = crate::crc::crc16(0xC0C1, &out);
    out.extend_from_slice(&crc.to_le_bytes());
    Ok(out)
}

impl Cx {
    /// The version an object kept as stored has its bytes of.
    pub fn stored_in(&self, st: &Stored) -> Version {
        st.version.unwrap_or(self.kept_version)
    }

    /// The bytes of a record kept as stored in the file's version, for the
    /// file: an entity at `place` linked to those around it. An error when
    /// its bytes do not read, which no place changes.
    fn stored_bytes(
        &self,
        rec: &Rec,
        st: &Stored,
        handle: u64,
        place: Option<Place>,
    ) -> Result<Vec<u8>, DwgError> {
        // Its class's number now, by its type's name (a proxy keeps its
        // class's as it was).
        let code = if rec.kind.starts_with("ACAD_PROXY_") {
            None
        } else {
            self.type_code(&rec.kind).filter(|c| *c >= 500)
        };
        let linked = match place.filter(|_| self.v <= Version::R2000) {
            Some(place) => Some(Stored {
                version: st.version,
                type_code: st.type_code,
                handle_bits: st.handle_bits,
                bytes: relinked(&st.bytes, self.v, place)?,
            }),
            None => None,
        };
        stored_object(linked.as_ref().unwrap_or(st), self.v, handle, code)
    }

    /// Writes a record kept as stored: in the file's version as it was,
    /// of another as a proxy ([`proxy`]) or left out, counted. True when
    /// the record was one kept as stored.
    pub fn stored(&mut self, rec: &Rec, handle: u64) -> bool {
        self.stored_at(rec, handle, None)
    }

    /// [`Cx::stored`] for an entity at `place`: in R2000 linked to the
    /// entities around it now ([`relinked`]).
    pub fn stored_at(&mut self, rec: &Rec, handle: u64, place: Option<Place>) -> bool {
        let Some(st) = &rec.stored else {
            return false;
        };
        let from = self.stored_in(st);
        if from != self.v {
            // As a proxy of its class, its data as it was (mitcad#4877).
            if !proxy::write(self, rec, handle, place) {
                self.leave(
                    &format!("{} (stored in {})", rec.kind, from.name()),
                    proxy::NOT_WRITTEN,
                );
            }
            return true;
        }
        match self.stored_bytes(rec, st, handle, place) {
            Ok(bytes) => {
                self.out.insert(handle, bytes);
            }
            Err(e) => {
                let why = format!("its stored bytes do not read ({e})");
                self.leave(&rec.kind, &why);
            }
        }
        true
    }
}
