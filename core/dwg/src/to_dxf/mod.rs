// SPDX-License-Identifier: MIT
//! A drawing's 2D content as DXF's groups (mitcad#4752): every object of
//! the file decoded into the groups DXF gives it, so that the drafting
//! crate's DXF reader reads a `.dwg` as it reads a `.dxf` (its model
//! space, its layouts' paper spaces, its blocks, tables and objects).
//! DXF is the same database written as text: the specification lists
//! each field's DXF group beside it, and this module writes the field to
//! that group. No other reader's code is used.
//!
//! What it gives: the `HEADER` variables the reader reads ([`crate::header`]:
//! units, base point, extents, the handle seed) with the version and code page; the
//! classes; the tables (viewports, line types, layers, text styles,
//! views, named UCSs, applications, dimension styles, block records);
//! each block with its entities, the model space and the active layout's
//! paper space in
//! `ENTITIES`; the objects (dictionaries, layouts, groups, multiline
//! styles, image definitions, records, variables); the bodies of its flat
//! regions, when binary, in `ACDSDATA` ([`region`]). Entities are decoded
//! as listed in [`entities`]; a 3D entity is left to the 3D import and
//! counted, and [`convert_with_bodies`] gives it as it is stored, for the
//! drawing saved back into its own file ([`crate::bodies`]); one lifted
//! off the plane (an elevation, a 3D polyline) is written flat and
//! counted. A proxy entity and every object the module
//! does not decode are kept as stored ([`frame::raw_group`]), a proxy
//! entity also as DXF's `ACAD_PROXY_ENTITY` with its proxy graphics.
//!
//! Each group's `line` is the handle of the object it belongs to, so that
//! a defect the DXF reader finds names the object.

mod annotation;
mod carried;
pub(crate) mod context;
mod entities;
mod field;
pub(crate) mod frame;
mod hatch;
mod mleader;
mod objects;
mod region;
pub(crate) mod table;
mod tables;
mod views;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use mitcad_dxf::Pair;

use crate::bodies::Bodies;
use crate::classes::Class;
use crate::{DwgError, Version, container, header, objmap};

use frame::{EntCommon, Lt, Obj, lineweight_dxf};

/// A group's value as decoded; names are resolved when the groups are
/// written out.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum V {
    S(String),
    I(i64),
    R(f64),
    /// A handle, in hexadecimal.
    H(u64),
    /// The name of the table entry or block of this handle.
    N(u64),
}

/// Groups as they are decoded.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct G(pub Vec<(i32, V)>);

impl G {
    pub fn s(&mut self, code: i32, s: impl Into<String>) {
        self.0.push((code, V::S(s.into())));
    }
    pub fn i(&mut self, code: i32, v: i64) {
        self.0.push((code, V::I(v)));
    }
    pub fn r(&mut self, code: i32, v: f64) {
        self.0.push((code, V::R(v)));
    }
    /// An angle stored in radians, written in degrees.
    pub fn deg(&mut self, code: i32, radians: f64) {
        self.r(code, radians.to_degrees());
    }
    pub fn h(&mut self, code: i32, h: u64) {
        self.0.push((code, V::H(h)));
    }
    pub fn n(&mut self, code: i32, h: u64) {
        self.0.push((code, V::N(h)));
    }
    pub fn p2(&mut self, code: i32, p: [f64; 2]) {
        self.r(code, p[0]);
        self.r(code + 10, p[1]);
    }
    pub fn p3(&mut self, code: i32, p: [f64; 3]) {
        self.r(code, p[0]);
        self.r(code + 10, p[1]);
        self.r(code + 20, p[2]);
    }
    /// An extrusion direction (210), when it is not the drawing's own.
    pub fn extrusion(&mut self, e: [f64; 3]) {
        if e != [0.0, 0.0, 1.0] {
            self.p3(210, e);
        }
    }
    pub fn extend(&mut self, other: G) {
        self.0.extend(other.0);
    }
}

/// What an object is in DXF's sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// An entity of a block, a space, or an entity's follower.
    Entity,
    /// A block's `BLOCK` and `ENDBLK` entities and a `SEQEND`.
    BlockBegin,
    BlockEnd,
    Seqend,
    /// A table's record, by table.
    Record(&'static str),
    /// A table's control object, by table.
    Control(&'static str),
    /// An object of the `OBJECTS` section.
    Object,
    /// Not written (the viewport entity headers' control and records, a
    /// view or viewport that does not read, a 3D entity).
    Skip,
}

/// A block record's own data, for its `BLOCK`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BlockInfo {
    pub name: String,
    /// DXF 70 of its `BLOCK`.
    pub flags: i64,
    pub base: [f64; 3],
    pub xref_path: String,
    pub description: String,
    pub begin: u64,
    pub end: u64,
}

/// An object decoded.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub handle: u64,
    /// Its DXF type.
    pub kind: String,
    pub role: Role,
    pub owner: u64,
    pub reactors: Vec<u64>,
    pub xdic: Option<u64>,
    pub common: Option<EntCommon>,
    /// Its own groups (its subclasses').
    pub body: G,
    pub xdata: G,
    /// The objects it owns in order (a block record's entities, a
    /// polyline's vertices, a reference's attributes; R2004 on).
    pub owned: Option<Vec<u64>>,
    /// Its first and last owned entity (R13 to R2000).
    pub first_last: Option<(u64, u64)>,
    pub block: Option<BlockInfo>,
}

impl Item {
    fn new(handle: u64, kind: &str) -> Item {
        Item {
            handle,
            kind: kind.to_string(),
            role: Role::Object,
            owner: 0,
            reactors: Vec::new(),
            xdic: None,
            common: None,
            body: G::default(),
            xdata: G::default(),
            owned: None,
            first_last: None,
            block: None,
        }
    }
}

/// What the conversion keeps while it reads.
pub(crate) struct Cx {
    /// Names of table entries and blocks by handle.
    pub names: HashMap<u64, String>,
    pub flattened: usize,
    pub proxies: usize,
    pub three_d: BTreeMap<String, usize>,
    pub kept_raw: BTreeMap<String, usize>,
    pub not_drawn: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
    /// The handle of the object being decoded.
    pub current: u64,
    /// The entities whose heights differ (a line or polyline rising off
    /// the plane: 3D content, not 2D content at an elevation), by handle.
    pub sloped: HashSet<u64>,
    /// What each field read shows, by handle (mitcad#5155).
    pub fields: HashMap<u64, field::Shown>,
    /// The bodies of the file's data storage not taken yet, and those of
    /// the regions decoded, by their entities' handles (mitcad#4877).
    pub stored: BTreeMap<u64, Vec<u8>>,
    pub bodies: BTreeMap<u64, Vec<u8>>,
}

impl Cx {
    /// Counts an entity lifted off the plane by its heights.
    pub fn lifted(&mut self, zs: &[f64]) {
        if zs.iter().any(|z| *z != 0.0 && z.is_finite()) {
            self.flattened += 1;
            if zs.iter().any(|z| z.is_finite() && *z != zs[0]) {
                self.sloped.insert(self.current);
            }
        }
    }
}

/// A drawing's content as DXF's groups.
#[derive(Debug)]
pub struct Converted {
    pub version: Version,
    /// The groups, as a DXF file's (`0 SECTION` … `0 EOF`); each one's
    /// `line` is the handle of its object (0 for the sections').
    pub pairs: Vec<Pair>,
    /// Entities decoded, by DXF type.
    pub entities: BTreeMap<String, usize>,
    /// Entities shown only through their proxy graphics.
    pub proxies: usize,
    /// Objects and entities kept as stored, not decoded, by type.
    pub kept_raw: BTreeMap<String, usize>,
    /// Entities kept as stored without proxy graphics, so drawn by
    /// nothing, by type (counted in `kept_raw` too).
    pub not_drawn: BTreeMap<String, usize>,
    /// The drawing's 2D content: entities in its plane or parallel to it,
    /// decoded or shown by their proxy graphics (block references,
    /// viewports, polylines' vertices and lines rising off the plane none
    /// by themselves; mitcad#4752: a drawing with none has only 3D
    /// content).
    pub plane_entities: usize,
    /// Entities lifted off the drawing's plane (an elevation, a 3D
    /// polyline), written flat.
    pub flattened: usize,
    /// 3D entities, the 3D import's, left out, by type.
    pub three_d: BTreeMap<String, usize>,
    /// Objects of the map that could not be read at all.
    pub failed: usize,
    pub warnings: Vec<String>,
}

/// The table controls' object types and their tables.
fn control_table(code: u16) -> Option<&'static str> {
    Some(match code {
        0x30 => "BLOCK_RECORD",
        0x32 => "LAYER",
        0x34 => "STYLE",
        0x38 => "LTYPE",
        0x3C => "VIEW",
        0x3E => "UCS",
        0x40 => "VPORT",
        0x42 => "APPID",
        0x44 => "DIMSTYLE",
        _ => return None,
    })
}

/// The tables in the order of a DXF file's `TABLES`; the viewport and
/// view tables only with entries (mitcad#4877: without them the drafting
/// crate's writer makes the active viewport).
const TABLES: [&str; 9] = [
    "VPORT",
    "LTYPE",
    "LAYER",
    "STYLE",
    "VIEW",
    "UCS",
    "APPID",
    "DIMSTYLE",
    "BLOCK_RECORD",
];

/// The DWG code page numbers' names (`$DWGCODEPAGE`).
fn codepage_name(n: u16) -> String {
    let name = match n {
        1 => "US_ASCII",
        2 => "ISO8859_1",
        3 => "ISO8859_2",
        4 => "ISO8859_3",
        5 => "ISO8859_4",
        6 => "ISO8859_5",
        7 => "ISO8859_6",
        8 => "ISO8859_7",
        9 => "ISO8859_8",
        10 => "ISO8859_9",
        11 => "DOS437",
        12 => "DOS850",
        13 => "DOS852",
        14 => "DOS855",
        15 => "DOS857",
        16 => "DOS860",
        17 => "DOS861",
        18 => "DOS863",
        19 => "DOS864",
        20 => "DOS865",
        21 => "DOS869",
        22 => "DOS932",
        23 => "MACINTOSH",
        24 => "BIG5",
        25 => "KSC5601",
        26 => "JOHAB",
        27 => "DOS866",
        28 => "ANSI_1250",
        29 => "ANSI_1251",
        31 => "GB2312",
        32 => "ANSI_1253",
        33 => "ANSI_1254",
        34 => "ANSI_1255",
        35 => "ANSI_1256",
        36 => "ANSI_1257",
        37 => "ANSI_874",
        38 => "ANSI_932",
        39 => "ANSI_936",
        40 => "ANSI_949",
        41 => "ANSI_950",
        42 => "ANSI_1361",
        44 => "ANSI_1258",
        _ => "ANSI_1252",
    };
    name.to_string()
}

/// The upper half of code page 1252 (0x80 to 0x9F; the rest is Latin-1).
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

/// A text of a drawing before R2007 (its bytes as Latin-1 characters) as
/// a DXF reader reads the file's line: code page 1252 (as an ASCII DXF
/// of the same drawing reads; an Asian code page's texts are taken from
/// there by the renderer through `$DWGCODEPAGE`).
fn cp1252(s: &str) -> String {
    s.chars()
        .map(|c| match c as u32 {
            n @ 0x80..=0x9F => CP1252_HIGH[(n - 0x80) as usize],
            _ => c,
        })
        .collect()
}

/// Reads a drawing's content as DXF's groups.
pub fn convert(bytes: &[u8]) -> Result<Converted, DwgError> {
    let (v, sections) = container::read(bytes)?;
    let map = objmap::read(&sections.handles)?;
    Ok(convert_sections(v, &sections, &map))
}

/// [`convert`], with the drawing's 3D entities as the file stores them
/// ([`crate::bodies`]): each has a record in the groups' `OBJECTS`, its
/// bytes beside them, for [`crate::from_dxf::write_with_bodies`].
pub fn convert_with_bodies(bytes: &[u8]) -> Result<(Converted, Bodies), DwgError> {
    let (v, sections) = container::read(bytes)?;
    let map = objmap::read(&sections.handles)?;
    let mut bodies = Bodies::default();
    let converted = convert_all(v, &sections, &map, Some(&mut bodies));
    Ok((converted, bodies))
}

/// Reads the content of a file's sections and object map as DXF's groups:
/// those of a whole file, or a damaged file's as far as they could be read
/// (Recover, mitcad#5229).
pub(crate) fn convert_sections(
    v: Version,
    sections: &container::Sections,
    map: &BTreeMap<u64, u64>,
) -> Converted {
    convert_all(v, sections, map, None)
}

/// [`convert_sections`], with the 3D entities into `bodies` when given.
fn convert_all(
    v: Version,
    sections: &container::Sections,
    map: &BTreeMap<u64, u64>,
    mut bodies: Option<&mut Bodies>,
) -> Converted {
    let mut warnings = Vec::new();
    let vars = match header::read(&sections.header, v, sections.maintenance) {
        Ok(h) => Some(h),
        Err(e) => {
            warnings.push(format!(
                "the header variables could not be read ({e}): the drawing is unitless"
            ));
            None
        }
    };
    let classes = match crate::classes::read(&sections.classes, v, sections.maintenance) {
        Ok(c) => c,
        Err(e) => {
            warnings.push(format!(
                "the classes could not be read ({e}): objects of class types are kept as stored"
            ));
            Vec::new()
        }
    };
    let stored = match sections
        .data_storage
        .as_deref()
        .map(crate::datastore::brep_records)
    {
        Some(Ok(bodies)) => bodies,
        Some(Err(e)) => {
            warnings.push(format!(
                "the data storage could not be read ({e}): regions stored there are missing"
            ));
            BTreeMap::new()
        }
        None => BTreeMap::new(),
    };
    let mut cx = Cx {
        names: HashMap::new(),
        flattened: 0,
        proxies: 0,
        three_d: BTreeMap::new(),
        kept_raw: BTreeMap::new(),
        not_drawn: BTreeMap::new(),
        warnings,
        current: 0,
        sloped: HashSet::new(),
        fields: HashMap::new(),
        stored,
        bodies: BTreeMap::new(),
    };
    let mut items: BTreeMap<u64, Item> = BTreeMap::new();
    let mut failed = 0usize;
    for (&handle, &offset) in map {
        let item = match frame::read(&sections.objects, offset as usize, v, &classes) {
            Ok(mut o) if o.handle == handle => {
                cx.current = handle;
                decode(&mut o, &mut cx)
            }
            Ok(_) => Err(DwgError::Corrupt(
                "the map's object has another handle".to_string(),
            )),
            Err(e) => Err(e),
        };
        match item {
            Ok(item) => {
                items.insert(handle, item);
            }
            Err(_) => {
                failed += 1;
                if let Some(bodies) = bodies.as_deref_mut() {
                    carried::unread(bodies, &sections.objects, offset as usize, v, &classes);
                }
            }
        }
    }
    if failed > 0 {
        cx.warnings.push(format!(
            "{failed} objects of the file could not be read: they are left out"
        ));
    }
    field::fill_cells(&mut items, &cx.fields);
    number_viewports(&mut items);
    number_anonymous_blocks(&mut items, &mut cx.names);
    line_type_indexes(&mut items);
    if let Some(bodies) = bodies {
        carried::gather(&mut items, bodies, sections, map, &classes, v, &mut cx);
    }
    let mut entities: BTreeMap<String, usize> = BTreeMap::new();
    let mut plane_entities = 0;
    for item in items.values() {
        if item.role == Role::Entity && item.common.is_some() {
            *entities.entry(item.kind.clone()).or_default() += 1;
            if in_plane(item, &cx.sloped) {
                plane_entities += 1;
            }
        }
    }
    let mut out = Out {
        pairs: Vec::new(),
        names: &cx.names,
        line: 0,
        pre2007: v < Version::R2007,
    };
    out.header(v, sections.codepage, vars.as_ref(), &items);
    out.classes(&classes);
    out.tables(&items);
    let layout = Layout::of(&items);
    out.blocks(&items, &layout);
    out.entities(&items, &layout);
    out.objects(&items);
    out.bodies(&cx.bodies);
    out.line = 0;
    out.group(0, V::S("EOF".to_string()));
    let pairs = out.pairs;
    Converted {
        version: v,
        pairs,
        entities,
        proxies: cx.proxies,
        kept_raw: cx.kept_raw,
        not_drawn: cx.not_drawn,
        plane_entities,
        flattened: cx.flattened,
        three_d: cx.three_d,
        failed,
        warnings: cx.warnings,
    }
}

/// Decodes one object into its item.
fn decode(o: &mut Obj, cx: &mut Cx) -> Result<Item, DwgError> {
    let mut item = Item::new(o.handle, &o.type_name);
    if o.entity {
        let common = frame::entity_common(o)?;
        item.owner = common.owner;
        item.reactors = common.reactors.clone();
        item.xdic = common.xdic;
        item.common = Some(common);
        item.role = Role::Entity;
        let at = (o.data.position(), o.handles.position());
        if let Err(e) = entities::convert(o, &mut item, cx) {
            // Kept as stored, its common data read: shown through its
            // proxy graphics when it has them.
            o.data.set_position(at.0);
            o.handles.set_position(at.1);
            item.kind = o.type_name.clone();
            item.body = G::default();
            item.owned = None;
            item.first_last = None;
            entities::keep(o, &mut item, cx, &e.to_string());
        }
    } else {
        let common = frame::object_common(o)?;
        item.owner = common.owner;
        item.reactors = common.reactors;
        item.xdic = common.xdic;
        if let Some(table) = control_table(o.type_code) {
            item.role = Role::Control(table);
            item.kind = "TABLE".to_string();
            // Its entries in the table's order.
            let n = o.data.bl().unwrap_or(0).max(0) as usize;
            let mut entries = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                match o.h() {
                    Ok(h) => entries.push(h),
                    Err(_) => break,
                }
            }
            item.owned = Some(entries);
        } else if o.type_code == crate::objects::VP_ENT_HDR_CONTROL {
            // DXF has no such table, and the DWG writer makes its control:
            // kept as stored, each file written had one more (mitcad#6406).
            item.role = Role::Skip;
        } else {
            let at = (o.data.position(), o.handles.position());
            let done = tables::convert(o, &mut item, cx).and_then(|done| {
                if done {
                    Ok(())
                } else {
                    objects::convert(o, &mut item, cx)
                }
            });
            if let Err(e) = done {
                // Kept as stored from its own data on, as an entity is.
                o.data.set_position(at.0);
                o.handles.set_position(at.1);
                item.kind = o.type_name.clone();
                item.body = G::default();
                item.owned = None;
                item.first_last = None;
                item.block = None;
                objects::keep(o, &mut item, cx, &e.to_string());
            }
        }
    }
    item.xdata = frame::xdata(o);
    Ok(item)
}

/// Gives each anonymous block a name of its own. A file may store an
/// anonymous block record's name as its bare prefix (`*D`, `*U`, `*X`,
/// …) and leave the number to the program that opens it, and a DXF file
/// names each block once: a reader keeps one `*D` and loses the other
/// dimensions' blocks. A bare name, and an anonymous name a block before
/// it has already, gets the next number of its prefix that no block of
/// the file has (`*D1`, `*D2`, …); the references by handle (a
/// dimension's or an insert's block) follow through `names`.
/// Whether a decoded entity is 2D content of its own: not sloped off the
/// plane (one at an elevation is), not a block reference, a viewport or a
/// polyline's vertex, and a proxy only with graphics.
fn in_plane(item: &Item, sloped: &HashSet<u64>) -> bool {
    if sloped.contains(&item.handle) {
        return false;
    }
    match item.kind.as_str() {
        "INSERT" | "MINSERT" | "VIEWPORT" | "VERTEX" | "SEQEND" => false,
        "ACAD_PROXY_ENTITY" => item
            .body
            .0
            .iter()
            .any(|(code, value)| *code == 92 && matches!(value, V::I(n) if *n > 0)),
        _ => true,
    }
}

fn number_anonymous_blocks(items: &mut BTreeMap<u64, Item>, names: &mut HashMap<u64, String>) {
    let records: Vec<u64> = items
        .values()
        .filter(|i| i.role == Role::Record("BLOCK_RECORD") && i.block.is_some())
        .map(|i| i.handle)
        .collect();
    let mut taken: HashSet<String> = records
        .iter()
        .filter_map(|h| items.get(h)?.block.as_ref())
        .map(|b| b.name.to_ascii_uppercase())
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut next: HashMap<String, u64> = HashMap::new();
    for handle in records {
        let Some(item) = items.get_mut(&handle) else {
            continue;
        };
        let Some(block) = item.block.as_mut() else {
            continue;
        };
        let name = block.name.clone();
        let upper = name.to_ascii_uppercase();
        let bare = name.len() == 2 && name.starts_with('*');
        let repeated = name.starts_with('*') && seen.contains(&upper);
        if !bare && !repeated {
            seen.insert(upper);
            continue;
        }
        let prefix: String = name.chars().take_while(|c| !c.is_ascii_digit()).collect();
        let counter = next.entry(prefix.to_ascii_uppercase()).or_insert(1);
        let fresh = loop {
            let candidate = format!("{prefix}{counter}");
            *counter += 1;
            if taken.insert(candidate.to_ascii_uppercase()) {
                break candidate;
            }
        };
        seen.insert(fresh.to_ascii_uppercase());
        block.name = fresh.clone();
        for (code, value) in &mut item.body.0 {
            if *code == 2 && *value == V::S(name.clone()) {
                *value = V::S(fresh.clone());
            }
        }
        names.insert(handle, fresh);
    }
}

/// Numbers the viewports as DXF does (DWG keeps no number): in each
/// layout the first one (the paper's own) 1, every other one from 2 on.
fn number_viewports(items: &mut BTreeMap<u64, Item>) {
    let layout = Layout::of(items);
    let mut by_owner: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for item in items.values() {
        if item.kind == "VIEWPORT" && item.role == Role::Entity {
            by_owner
                .entry(layout.owner(item))
                .or_default()
                .push(item.handle);
        }
    }
    let mut next = 2i64;
    for handles in by_owner.values() {
        for (k, h) in handles.iter().enumerate() {
            let id = if k == 0 {
                1
            } else {
                let id = next;
                next += 1;
                id
            };
            if let Some(item) = items.get_mut(h)
                && let Some(slot) = item.body.0.iter_mut().find(|(c, _)| *c == 69)
            {
                slot.1 = V::I(id);
            }
        }
    }
}

/// A multiline style's line types named by their index in the line type
/// table (before R2018), by the entries' names.
fn line_type_indexes(items: &mut BTreeMap<u64, Item>) {
    let table: Vec<u64> = items
        .values()
        .find(|i| i.role == Role::Control("LTYPE"))
        .and_then(|i| i.owned.clone())
        .unwrap_or_default();
    for item in items.values_mut() {
        if item.kind != "MLINESTYLE" || item.role != Role::Object {
            continue;
        }
        for (code, value) in &mut item.body.0 {
            if *code == 6
                && let V::I(i) = *value
            {
                *value = match usize::try_from(i).ok().and_then(|i| table.get(i)) {
                    Some(h) => V::N(*h),
                    None => V::S("Continuous".to_string()),
                };
            }
        }
    }
}

/// The spaces' block records.
struct Layout {
    model: u64,
    /// The active layout's paper space (`*Paper_Space`).
    paper: u64,
}

impl Layout {
    fn of(items: &BTreeMap<u64, Item>) -> Layout {
        let find = |name: &str| {
            items
                .values()
                .find(|i| {
                    i.block
                        .as_ref()
                        .is_some_and(|b| b.name.eq_ignore_ascii_case(name))
                })
                .map_or(0, |i| i.handle)
        };
        Layout {
            model: find("*Model_Space"),
            paper: find("*Paper_Space"),
        }
    }

    /// The owner of an entity: its own, or its space's record.
    fn owner(&self, item: &Item) -> u64 {
        match item.common.as_ref().map(|c| c.entmode) {
            Some(1) => self.paper,
            Some(2) => self.model,
            _ => item.owner,
        }
    }
}

/// The groups written out.
struct Out<'a> {
    pairs: Vec<Pair>,
    names: &'a HashMap<u64, String>,
    /// The handle of the object being written.
    line: u64,
    pre2007: bool,
}

/// A real as DXF text: the shortest decimal that reads back exactly (no
/// exponent); 0 for a value that is not finite.
fn real_text(x: f64) -> String {
    if x.is_finite() {
        format!("{x}")
    } else {
        "0".to_string()
    }
}

impl Out<'_> {
    fn group(&mut self, code: i32, value: V) {
        let value = match value {
            V::S(s) => {
                if self.pre2007 {
                    cp1252(&s)
                } else {
                    s
                }
            }
            V::I(i) => i.to_string(),
            V::R(x) => real_text(x),
            V::H(h) => format!("{h:X}"),
            V::N(h) => match self.names.get(&h) {
                Some(n) => n.clone(),
                // A layer that is not there: layer 0.
                None if code == 8 => "0".to_string(),
                None if code == 6 => "Continuous".to_string(),
                None => String::new(),
            },
        };
        self.pairs.push(Pair {
            code,
            value,
            line: self.line as usize,
        });
    }

    fn s(&mut self, code: i32, s: &str) {
        self.group(code, V::S(s.to_string()));
    }

    fn groups(&mut self, g: &G) {
        for (code, value) in &g.0 {
            self.group(*code, value.clone());
        }
    }

    fn section(&mut self, name: &str) {
        self.line = 0;
        self.s(0, "SECTION");
        self.s(2, name);
    }

    fn end_section(&mut self) {
        self.line = 0;
        self.s(0, "ENDSEC");
    }

    fn header(
        &mut self,
        v: Version,
        codepage: u16,
        vars: Option<&header::HeaderVars>,
        items: &BTreeMap<u64, Item>,
    ) {
        self.section("HEADER");
        self.s(9, "$ACADVER");
        self.s(1, v.id());
        self.s(9, "$DWGCODEPAGE");
        self.s(3, &codepage_name(codepage));
        if let Some(vars) = vars {
            if let Some(u) = vars.insunits {
                self.s(9, "$INSUNITS");
                self.group(70, V::I(i64::from(u)));
            }
            // The base point an external reference of the drawing is
            // placed by (mitcad#5192).
            for (name, p) in [
                ("$INSBASE", vars.insbase),
                ("$EXTMIN", vars.extmin),
                ("$EXTMAX", vars.extmax),
            ] {
                if let Some(p) = p.filter(|p| p.iter().all(|c| c.abs() < 1e19)) {
                    self.s(9, name);
                    for (k, c) in p.iter().enumerate() {
                        self.group(10 + 10 * k as i32, V::R(*c));
                    }
                }
            }
            // The clip frame of clipped references (mitcad#5215).
            if let Some(x) = vars.xclipframe {
                self.s(9, "$XCLIPFRAME");
                self.group(280, V::I(i64::from(x)));
            }
            // A polyline's spline fit (mitcad#5320): the segments and the
            // type when another than a new drawing's (8, cubic).
            if let Some(n) = vars.splinesegs.filter(|n| !matches!(n, 0 | 8)) {
                self.s(9, "$SPLINESEGS");
                self.group(70, V::I(i64::from(n)));
            }
            if vars.splinetype == Some(5) {
                self.s(9, "$SPLINETYPE");
                self.group(70, V::I(5));
            }
        }
        // The handle seed: past every handle of the file.
        let last = items.keys().next_back().copied().unwrap_or(0);
        let seed = vars
            .and_then(|h| h.handseed)
            .unwrap_or(0)
            .max(last.saturating_add(1));
        self.s(9, "$HANDSEED");
        self.group(5, V::H(seed));
        self.end_section();
    }

    fn classes(&mut self, classes: &[Class]) {
        self.section("CLASSES");
        for c in classes {
            self.s(0, "CLASS");
            self.s(1, &c.dxf_name);
            self.s(2, &c.cpp_name);
            self.s(3, &c.app_name);
            self.group(90, V::I(i64::from(c.flags)));
            self.group(91, V::I(0));
            self.group(280, V::I(0));
            self.group(281, V::I(i64::from(c.entity)));
        }
        self.end_section();
    }

    /// The head of a record: its type, handle, reactors, extension
    /// dictionary and owner.
    fn head(&mut self, item: &Item, handle_code: i32, owner: u64) {
        self.line = item.handle;
        self.s(0, &item.kind);
        self.group(handle_code, V::H(item.handle));
        if !item.reactors.is_empty() {
            self.s(102, "{ACAD_REACTORS");
            for r in &item.reactors {
                self.group(330, V::H(*r));
            }
            self.s(102, "}");
        }
        if let Some(x) = item.xdic {
            self.s(102, "{ACAD_XDICTIONARY");
            self.group(360, V::H(x));
            self.s(102, "}");
        }
        self.group(330, V::H(owner));
    }

    fn tables(&mut self, items: &BTreeMap<u64, Item>) {
        self.section("TABLES");
        for table in TABLES {
            let control = items.values().find(|i| i.role == Role::Control(table));
            let records: Vec<&Item> = items
                .values()
                .filter(|i| i.role == Role::Record(table))
                .collect();
            if matches!(table, "VPORT" | "VIEW") && records.is_empty() {
                continue;
            }
            self.line = control.map_or(0, |c| c.handle);
            self.s(0, "TABLE");
            self.s(2, table);
            if let Some(c) = control {
                self.group(5, V::H(c.handle));
                // Its reactors and extension dictionary (mitcad#5323): the
                // LAYER table's holds the saved layer states.
                if !c.reactors.is_empty() {
                    self.s(102, "{ACAD_REACTORS");
                    for r in &c.reactors {
                        self.group(330, V::H(*r));
                    }
                    self.s(102, "}");
                }
                if let Some(x) = c.xdic {
                    self.s(102, "{ACAD_XDICTIONARY");
                    self.group(360, V::H(x));
                    self.s(102, "}");
                }
            }
            self.group(330, V::H(0));
            self.s(100, "AcDbSymbolTable");
            self.group(70, V::I(records.len() as i64));
            // The dimension style table's own subclass, which a DXF reader
            // needs before its first record (the drafting writer's own
            // table head has it the same way).
            if table == "DIMSTYLE" {
                self.s(100, "AcDbDimStyleTable");
                self.group(71, V::I(0));
            }
            for r in records {
                let code = if table == "DIMSTYLE" { 105 } else { 5 };
                self.head(r, code, r.owner);
                self.s(100, "AcDbSymbolTableRecord");
                self.groups(&r.body);
                self.groups(&r.xdata);
            }
            self.line = 0;
            self.s(0, "ENDTAB");
        }
        self.end_section();
    }

    /// The entity groups of `AcDbEntity`: space, layer, line type,
    /// colour, line weight, scale, visibility, transparency, plot style.
    fn entity_common(&mut self, c: &EntCommon, paper: bool) {
        self.s(100, "AcDbEntity");
        if paper || c.entmode == 1 {
            self.group(67, V::I(1));
        }
        self.group(8, V::N(c.layer));
        match c.linetype {
            Lt::ByLayer => {}
            Lt::ByBlock => self.s(6, "ByBlock"),
            Lt::Continuous => self.s(6, "Continuous"),
            Lt::Handle(h) => self.group(6, V::N(h)),
        }
        if c.color != 256 && (0..=256).contains(&c.color) {
            self.group(62, V::I(i64::from(c.color)));
        }
        if let Some(rgb) = c.rgb.filter(|rgb| rgb >> 24 == 0xc2) {
            self.group(420, V::I(i64::from(rgb & 0xff_ffff)));
        }
        if c.lineweight != 29 {
            self.group(370, V::I(lineweight_dxf(c.lineweight)));
        }
        if c.linetype_scale != 1.0 {
            self.group(48, V::R(c.linetype_scale));
        }
        if c.invisible {
            self.group(60, V::I(1));
        }
        if let Some(t) = c.transparency.filter(|t| *t != 0) {
            self.group(440, V::I(i64::from(t)));
        }
        if c.plot_style.0 != 0 {
            self.group(380, V::I(i64::from(c.plot_style.0)));
        }
        if c.plot_style.1 != 0 {
            self.group(390, V::H(c.plot_style.1));
        }
        if let Some(m) = c.material {
            self.group(347, V::H(m));
        }
    }

    /// An entity and its followers (vertices, attributes and their end).
    fn entity(
        &mut self,
        items: &BTreeMap<u64, Item>,
        kids: &Kids,
        item: &Item,
        owner: u64,
        paper: bool,
    ) {
        let Some(c) = &item.common else {
            return;
        };
        self.head(item, 5, owner);
        self.entity_common(c, paper);
        self.groups(&item.body);
        self.groups(&item.xdata);
        let followers = kids.ordered(items, item.handle);
        if followers.is_empty() {
            return;
        }
        let mut seqend = None;
        for h in followers {
            let Some(f) = items.get(&h) else {
                continue;
            };
            match f.role {
                Role::Seqend => seqend = Some(f),
                Role::Entity => self.entity(items, kids, f, item.handle, paper),
                _ => {}
            }
        }
        if let Some(s) = seqend
            && let Some(c) = &s.common
        {
            self.head(s, 5, item.handle);
            self.entity_common(c, paper);
        }
    }

    fn blocks(&mut self, items: &BTreeMap<u64, Item>, layout: &Layout) {
        let kids = Kids::of(items, layout);
        self.section("BLOCKS");
        for record in items
            .values()
            .filter(|i| i.role == Role::Record("BLOCK_RECORD"))
        {
            let Some(b) = &record.block else {
                continue;
            };
            let space = record.handle == layout.model || record.handle == layout.paper;
            let paper = b.name.to_ascii_uppercase().starts_with("*PAPER_SPACE");
            let begin = items.get(&b.begin).filter(|i| i.role == Role::BlockBegin);
            self.line = record.handle;
            self.s(0, "BLOCK");
            self.group(5, V::H(b.begin));
            self.group(330, V::H(record.handle));
            match begin.and_then(|i| i.common.as_ref()) {
                Some(c) => self.entity_common(c, paper),
                None => {
                    self.s(100, "AcDbEntity");
                    self.s(8, "0");
                }
            }
            self.s(100, "AcDbBlockBegin");
            self.s(2, &b.name);
            self.group(70, V::I(b.flags));
            self.group(10, V::R(b.base[0]));
            self.group(20, V::R(b.base[1]));
            self.group(30, V::R(b.base[2]));
            self.s(3, &b.name);
            self.s(1, &b.xref_path);
            if !b.description.is_empty() {
                self.s(4, &b.description);
            }
            if !space {
                for h in kids.ordered(items, record.handle) {
                    if let Some(e) = items.get(&h).filter(|e| e.role == Role::Entity) {
                        self.entity(items, &kids, e, record.handle, paper);
                    }
                }
            }
            let end = items.get(&b.end).filter(|i| i.role == Role::BlockEnd);
            self.line = record.handle;
            self.s(0, "ENDBLK");
            self.group(5, V::H(b.end));
            self.group(330, V::H(record.handle));
            match end.and_then(|i| i.common.as_ref()) {
                Some(c) => self.entity_common(c, paper),
                None => {
                    self.s(100, "AcDbEntity");
                    self.s(8, "0");
                }
            }
            self.s(100, "AcDbBlockEnd");
        }
        self.end_section();
    }

    fn entities(&mut self, items: &BTreeMap<u64, Item>, layout: &Layout) {
        let kids = Kids::of(items, layout);
        self.section("ENTITIES");
        for (space, paper) in [(layout.model, false), (layout.paper, true)] {
            if space == 0 {
                continue;
            }
            for h in kids.ordered(items, space) {
                if let Some(e) = items.get(&h).filter(|e| e.role == Role::Entity) {
                    self.entity(items, &kids, e, space, paper);
                }
            }
        }
        self.end_section();
    }

    fn objects(&mut self, items: &BTreeMap<u64, Item>) {
        self.section("OBJECTS");
        for handle in object_order(items) {
            let Some(item) = items.get(&handle) else {
                continue;
            };
            self.head(item, 5, item.owner);
            self.groups(&item.body);
            self.groups(&item.xdata);
        }
        self.end_section();
    }

    /// The data section with the bodies of the regions whose body is in
    /// the binary form (mitcad#4877): a record of each, its region's
    /// handle, its size and its bytes. None without such a body.
    fn bodies(&mut self, bodies: &BTreeMap<u64, Vec<u8>>) {
        if bodies.is_empty() {
            return;
        }
        self.section("ACDSDATA");
        for (handle, body) in bodies {
            self.line = *handle;
            self.s(0, "ACDSRECORD");
            self.group(90, V::I(0));
            self.s(2, "AcDbDs::ID");
            self.group(280, V::I(10));
            self.group(320, V::H(*handle));
            self.s(2, "ASM_Data");
            self.group(280, V::I(15));
            self.group(94, V::I(body.len() as i64));
            let mut g = G::default();
            frame::binary(&mut g, 310, body);
            self.groups(&g);
        }
        self.end_section();
    }
}

/// The objects in the order a DXF file has them: the named objects
/// dictionary (the dictionary nothing owns) first, each dictionary
/// followed by its entries in its order and each object by what it owns,
/// depth first; then what is left, by handle, the same way; and of that
/// order the dictionaries before every other object. DWG TrueView
/// discards a drawing whose group or multiline style dictionary
/// (`ACAD_GROUP`, `ACAD_MLINESTYLE`) comes after a proxy object, as
/// handle order put the multileader and table styles.
fn object_order(items: &BTreeMap<u64, Item>) -> Vec<u64> {
    let objects: Vec<&Item> = items.values().filter(|i| i.role == Role::Object).collect();
    let mut owned: HashMap<u64, Vec<u64>> = HashMap::new();
    for o in &objects {
        owned.entry(o.owner).or_default().push(o.handle);
    }
    let roots: Vec<u64> = objects
        .iter()
        .filter(|i| i.kind == "DICTIONARY" && i.owner == 0)
        .chain(objects.iter())
        .map(|i| i.handle)
        .collect();
    let mut order = Vec::with_capacity(objects.len());
    let mut seen: HashSet<u64> = HashSet::new();
    for root in roots {
        let mut stack = vec![root];
        while let Some(h) = stack.pop() {
            let Some(item) = items.get(&h).filter(|i| i.role == Role::Object) else {
                continue;
            };
            if !seen.insert(h) {
                continue;
            }
            order.push(h);
            let mut kids: Vec<u64> = item
                .body
                .0
                .iter()
                .filter_map(|(code, v)| match (code, v) {
                    (350 | 360, V::H(k)) => Some(*k),
                    _ => None,
                })
                .collect();
            kids.extend(owned.get(&h).into_iter().flatten().copied());
            stack.extend(kids.into_iter().rev());
        }
    }
    let dictionary = |h: &u64| {
        items
            .get(h)
            .is_some_and(|i| matches!(i.kind.as_str(), "DICTIONARY" | "ACDBDICTIONARYWDFLT"))
    };
    let (mut first, rest): (Vec<u64>, Vec<u64>) = order.into_iter().partition(dictionary);
    first.extend(rest);
    first
}

/// The entities and followers each owner owns, in their order.
struct Kids {
    by_owner: HashMap<u64, Vec<u64>>,
}

impl Kids {
    fn of(items: &BTreeMap<u64, Item>, layout: &Layout) -> Kids {
        Kids::those(items, layout, |i| {
            matches!(i.role, Role::Entity | Role::Seqend)
        })
    }

    /// Those of the items that `are`.
    fn those(items: &BTreeMap<u64, Item>, layout: &Layout, are: impl Fn(&Item) -> bool) -> Kids {
        let mut by_owner: HashMap<u64, Vec<u64>> = HashMap::new();
        for item in items.values() {
            if are(item) {
                by_owner
                    .entry(layout.owner(item))
                    .or_default()
                    .push(item.handle);
            }
        }
        Kids { by_owner }
    }

    /// What `owner` owns: in its list's order (R2004 on), along the
    /// entities' links from its first to its last (before), then what is
    /// left by handle.
    fn ordered(&self, items: &BTreeMap<u64, Item>, owner: u64) -> Vec<u64> {
        let Some(kids) = self.by_owner.get(&owner) else {
            return Vec::new();
        };
        let set: HashSet<u64> = kids.iter().copied().collect();
        let mut out = Vec::with_capacity(kids.len());
        let mut seen: HashSet<u64> = HashSet::with_capacity(kids.len());
        if let Some(o) = items.get(&owner) {
            if let Some(list) = &o.owned {
                for h in list {
                    if set.contains(h) && seen.insert(*h) {
                        out.push(*h);
                    }
                }
            } else if let Some((first, last)) = o.first_last {
                let mut at = first;
                while set.contains(&at) && seen.insert(at) {
                    out.push(at);
                    if at == last {
                        break;
                    }
                    match items
                        .get(&at)
                        .and_then(|i| i.common.as_ref())
                        .and_then(|c| c.next)
                    {
                        Some(next) => at = next,
                        None => break,
                    }
                }
            }
        }
        for h in kids {
            if seen.insert(*h) {
                out.push(*h);
            }
        }
        out
    }
}
