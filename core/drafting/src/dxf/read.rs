// SPDX-License-Identifier: MIT
//! The drafting DXF reader (mitcad#4736): sections, tables, blocks and
//! entities; and full file fidelity (follow-up of mitcad#4733): the
//! file's handles and `$HANDSEED`, other applications' data, entities and
//! objects it does not read kept as the file has them, and no table entry
//! the file did not have.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use std::path::Path;

use mitcad_dxf::{Pair, Record, records, sections, tokenize, unicode_escapes};
use mitcad_geom2d::geometry::P2;

use super::{Defect, DxfRead};
use crate::entity::{
    self, Attrib, Color, Common, EntityKind, InfiniteLine, Insert, LinetypeRef, Lineweight,
    PlotStyleRef, Transparency, Vertex,
};
use crate::handle::{Handle, HandleSeed};
use crate::header::{Header, Measurement};
use crate::kinds::{
    AttDef, Image, MLine, MLineParams, MLineVertex, PdfUnderlay, Region, Solid, Tolerance, Viewport,
};
use crate::named_views::NamedView;
use crate::raw::{Attached, RawEntity, RawGroup, RawObject, XData, dxf_value};
use crate::rect::Rect;
use crate::space::Drafting;
use crate::styles::{Group, ImageDef, MLineElement, MLineStyle};
use crate::tables::{
    BlockDef, DimStyle, Layer, Linetype, LinetypeElement, LinetypeMark, Tables, TextStyle,
};
use crate::transform::Similarity;
use crate::ucs::NamedUcs;

// Hatches (mitcad#4746).
mod hatch;
// A clockwise hatch edge's angle turned, for the writer too.
pub(super) use hatch::turned;
// Layouts and their names (mitcad#4748).
mod layouts;
// A layout's paper as its sheet's size (mitcad#5032).
pub use layouts::{layout_object, layout_paper};
// A file's layout's tab order, after which the writer puts a new one
// (mitcad#5084).
pub(crate) use layouts::layout_tab;

/// Reads a DXF file into a drafting drawing.
pub fn read_file(path: impl AsRef<Path>) -> Result<DxfRead, String> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    read(&bytes)
}

/// Reads the bytes of an ASCII DXF file into a drafting drawing. Refused
/// only when the file is no ASCII DXF at all; entities it cannot read are
/// counted in the result and kept as the file has them.
pub fn read(bytes: &[u8]) -> Result<DxfRead, String> {
    let pairs = tokenize(bytes).map_err(|e| e.to_string())?;
    read_pairs(&pairs)
}

/// Reads a DXF file's groups into a drafting drawing: what [`read`] does
/// after the file's lines, for groups that come from elsewhere (a `.dwg`
/// drawing's objects, mitcad#4752, each group's `line` its object's
/// handle).
pub(crate) fn read_pairs(pairs: &[Pair]) -> Result<DxfRead, String> {
    let sections = sections(pairs);
    if sections.is_empty() {
        return Err("the file has no DXF sections".to_string());
    }
    // New handles start past every handle the file uses.
    let used = sections
        .iter()
        .filter(|s| s.name != "HEADER")
        .flat_map(|s| s.pairs.iter())
        .filter(|p| p.code == 5 || p.code == 105)
        .filter_map(|p| Handle::parse_hex(&p.value))
        .max()
        .unwrap_or(Handle::NONE);
    let mut reader = Reader::new(Handle(used.0.saturating_add(1)));
    for section in sections.iter().filter(|s| s.name == "HEADER") {
        reader.header(section.pairs);
    }
    for section in sections.iter().filter(|s| s.name == "CLASSES") {
        reader.classes(&records(section.pairs));
    }
    // A newer file's region bodies (mitcad#5218), before the blocks' and
    // the spaces' entities.
    for section in sections.iter().filter(|s| s.name == "ACDSDATA") {
        reader.asm_data(&records(section.pairs));
    }
    let tables: Vec<Record<'_>> = sections
        .iter()
        .filter(|s| s.name == "TABLES")
        .flat_map(|s| records(s.pairs))
        .collect();
    reader.tables(&tables);
    let blocks: Vec<Record<'_>> = sections
        .iter()
        .filter(|s| s.name == "BLOCKS")
        .flat_map(|s| records(s.pairs))
        .collect();
    reader.declare_blocks(&blocks);
    reader.fill_blocks(&blocks);
    reader.place_block_inserts();
    for section in sections.iter().filter(|s| s.name == "ENTITIES") {
        let records = records(section.pairs);
        reader.entities(&records, Target::Model);
    }
    for section in sections.iter().filter(|s| s.name == "OBJECTS") {
        reader.objects(&records(section.pairs));
    }
    let mut read = reader.finish();
    // Annotative objects' scales from their context data (mitcad#4901).
    crate::annotation::read_annotative(&mut read);
    // References' clip boundaries (mitcad#5215).
    crate::xref::clip::dxf::read_clips(&mut read);
    Ok(read)
}

/// Where an entity goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Model,
    /// A block definition, by its handle.
    Block(Handle),
    /// A layout's paper space (mitcad#4748), by its place among the
    /// reader's paper keys.
    Paper(usize),
    /// A block whose entities are left out (a block without its record).
    Skipped,
}

/// The paper space of the `ENTITIES` section's paper space entities (DXF
/// 67 1) and of the block `*Paper_Space`: the active layout's.
pub(crate) const ACTIVE_PAPER: &str = "*Paper_Space";

/// Why an entity is not read (it is then kept as the file has it).
enum Skip {
    /// Not read by this reader yet: what it is.
    NotRead(String),
    /// Its groups are wrong: why.
    Defect(String),
}

impl From<mitcad_dxf::Error> for Skip {
    fn from(e: mitcad_dxf::Error) -> Skip {
        Skip::Defect(e.to_string())
    }
}

/// How an entity's own coordinates lie on the drawing's plane: DXF's
/// object coordinate system, by its extrusion direction (210, 220, 230).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ocs {
    /// The drawing's own axes.
    Flat,
    /// Seen from below (extrusion 0, 0, -1): x mirrored.
    Mirrored,
}

/// A block record of the `BLOCK_RECORD` table, kept until its block is
/// read.
struct BlockRecord {
    handle: Option<Handle>,
    attached: Attached,
    /// Its groups but its handle and name.
    groups: Vec<RawGroup>,
    /// All its groups but its handle (kept raw when it has no block).
    raw: Vec<RawGroup>,
}

struct Reader {
    drafting: Drafting,
    /// The file's header, its variables as read (mitcad#4900).
    header: Header,
    /// Whether the file says its `$MEASUREMENT`; else it follows the unit.
    measurement_read: bool,
    /// The header's variables the file gave, upper case: a variable the
    /// variable dictionary also holds is the header's (mitcad#5033).
    header_vars: HashSet<String>,
    /// Lowercase names to handles.
    layers: HashMap<String, Handle>,
    linetypes: HashMap<String, Handle>,
    /// The file (DXF 3) of every `STYLE` entry by its handle: the shape
    /// files and fonts complex line types name (mitcad#4903).
    style_files: HashMap<Handle, String>,
    styles: HashMap<String, Handle>,
    dim_styles: HashMap<String, Handle>,
    blocks: HashMap<String, Handle>,
    block_records: HashMap<String, BlockRecord>,
    /// The handles given out so far: the file's and new ones.
    used: HashSet<Handle>,
    /// Handles the file uses more than once.
    clashes: usize,
    continuous: Handle,
    current_layer: Option<String>,
    current_text_style: Option<String>,
    current_dim_style: Option<String>,
    read: BTreeMap<String, usize>,
    /// The paper spaces read (mitcad#4748), by their blocks' names.
    paper_keys: Vec<String>,
    not_read: BTreeMap<String, usize>,
    defects: Vec<Defect>,
    warnings: Vec<String>,
    warned: HashSet<String>,
    /// The bodies a newer file keeps in its data storage section
    /// (`ACDSDATA`, mitcad#5218), by their entities' handles: a region's
    /// loops are read from them.
    asm_data: HashMap<Handle, Vec<u8>>,
    /// The layout each paper space view names in MitCad's extended data
    /// (mitcad#5226), by the view's handle; its sheet is put in once the
    /// layouts are read.
    view_layouts: Vec<(Handle, String)>,
    /// The regions whose body was not read (mitcad#5317), by their
    /// handles in the drawing.
    unread_regions: Vec<Handle>,
    /// The texts of the further columns of the MTEXT read next, kept as
    /// linked texts of their own (R2007 to R2013, mitcad#5249).
    column_texts: Vec<String>,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// A record's name (DXF 2), trimmed; None when empty.
fn name_of(record: &Record<'_>) -> Option<String> {
    record
        .string(2)
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
}

/// A record's handle in group `code` (5, or 105 for a dimension style).
fn handle_of(record: &Record<'_>, code: i32) -> Option<Handle> {
    record.string(code).and_then(Handle::parse_hex)
}

fn raw(p: &Pair) -> RawGroup {
    RawGroup(p.code, p.value.clone())
}

/// The first value of a group among raw groups.
fn first(groups: &[RawGroup], code: i32) -> Option<&str> {
    groups.iter().find(|g| g.0 == code).map(|g| g.1.as_str())
}

fn int_of(g: &RawGroup) -> i64 {
    let t = g.1.trim();
    t.parse::<i64>()
        .ok()
        .or_else(|| {
            t.parse::<f64>()
                .ok()
                .filter(|v| v.fract() == 0.0)
                .map(|v| v as i64)
        })
        .unwrap_or(0)
}

fn real_of(g: &RawGroup) -> f64 {
    g.1.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// A complex line type's element as its groups come (mitcad#4903).
struct ElementGroups {
    dash: usize,
    flags: i64,
    code: u32,
    text: String,
    style: Handle,
    scale: f64,
    rotation: f64,
    offset: P2,
}

impl ElementGroups {
    /// The element; None for a shape without a number or a text without
    /// letters.
    fn finish(self, files: &HashMap<Handle, String>) -> Option<LinetypeElement> {
        let mark = if self.flags & 4 != 0 {
            (self.code != 0).then_some(LinetypeMark::Shape { code: self.code })?
        } else {
            (!self.text.is_empty()).then(|| LinetypeMark::Text {
                text: self.text.clone(),
            })?
        };
        Some(LinetypeElement {
            dash: self.dash,
            mark,
            style: self.style,
            font: files.get(&self.style).cloned().unwrap_or_default(),
            scale: self.scale,
            rotation: self.rotation,
            absolute: self.flags & 1 != 0,
            offset: self.offset,
        })
    }
}

/// A line type's shapes and texts (DXF 74 after a pattern entry's 49,
/// then 75, 340, 46, 50, 44, 45 and 9), each by the entry it follows;
/// `files` gives the file of the `STYLE` entry each names.
fn linetype_elements(groups: &[RawGroup], files: &HashMap<Handle, String>) -> Vec<LinetypeElement> {
    let mut out = Vec::new();
    let mut dashes = 0usize;
    let mut open: Option<ElementGroups> = None;
    for g in groups {
        match g.0 {
            49 | 74 => {
                if let Some(e) = open.take().and_then(|e| e.finish(files)) {
                    out.push(e);
                }
                if g.0 == 49 {
                    dashes += 1;
                    continue;
                }
                let flags = int_of(g);
                if flags & 6 != 0 && dashes > 0 {
                    open = Some(ElementGroups {
                        dash: dashes - 1,
                        flags,
                        code: 0,
                        text: String::new(),
                        style: Handle::NONE,
                        scale: 1.0,
                        rotation: 0.0,
                        offset: [0.0, 0.0],
                    });
                }
            }
            _ => {
                let Some(e) = open.as_mut() else {
                    continue;
                };
                match g.0 {
                    75 => e.code = u32::try_from(int_of(g)).unwrap_or(0),
                    340 => e.style = Handle::parse_hex(&g.1).unwrap_or(Handle::NONE),
                    46 => e.scale = real_of(g),
                    50 => e.rotation = real_of(g).to_radians(),
                    44 => e.offset[0] = real_of(g),
                    45 => e.offset[1] = real_of(g),
                    9 => e.text = g.1.clone(),
                    _ => {}
                }
            }
        }
    }
    if let Some(e) = open.and_then(|e| e.finish(files)) {
        out.push(e);
    }
    out
}

/// A layer's description (mitcad#4748): the second 1000 group of its
/// `AcAecLayerStandard` extended data, which stays with the layer (the
/// writer writes it from the description).
fn layer_description(attached: &Attached) -> String {
    attached
        .xdata_of("AcAecLayerStandard")
        .and_then(|x| x.groups.iter().filter(|g| g.0 == 1000).nth(1))
        .map(|g| g.1.clone())
        .unwrap_or_default()
}

/// A colour by its index: 0 by block, 256 (or out of range) by layer.
fn color_index(index: i64) -> Color {
    match index.unsigned_abs() {
        0 => Color::ByBlock,
        i @ 1..=255 => Color::Index(i as u8),
        _ => Color::ByLayer,
    }
}

/// What a record carries for other applications (its extension
/// dictionary, reactors, other `102` groups and extended data) and its
/// other groups but its handle (group `handle_code`) and its owner (a
/// `330` before any other group).
fn split_attached(pairs: &[Pair], handle_code: i32) -> (Attached, Vec<RawGroup>) {
    let mut out = Attached::default();
    let mut rest: Vec<RawGroup> = Vec::new();
    let mut i = 0;
    while i < pairs.len() {
        let p = &pairs[i];
        if p.code == 1001 {
            // Extended data, to the record's end.
            for q in &pairs[i..] {
                if q.code == 1001 {
                    out.xdata.push(XData {
                        app: q.value.trim().to_string(),
                        groups: Vec::new(),
                    });
                } else if let Some(x) = out.xdata.last_mut() {
                    x.groups.push(raw(q));
                }
            }
            break;
        }
        if p.code == 102 && p.value.trim_start().starts_with('{') {
            let app = p.value.trim().trim_start_matches('{').to_ascii_uppercase();
            let mut j = i + 1;
            while j < pairs.len() && !(pairs[j].code == 102 && pairs[j].value.trim() == "}") {
                j += 1;
            }
            let inner = &pairs[i + 1..j];
            match app.as_str() {
                "ACAD_XDICTIONARY" => {
                    if let Some(h) = inner
                        .iter()
                        .filter(|q| q.code == 360)
                        .find_map(|q| Handle::parse_hex(&q.value))
                    {
                        out.xdictionary = h;
                    }
                }
                "ACAD_REACTORS" => out.reactors.extend(
                    inner
                        .iter()
                        .filter(|q| q.code == 330)
                        .filter_map(|q| Handle::parse_hex(&q.value)),
                ),
                _ => {
                    out.app_groups.push(raw(p));
                    out.app_groups.extend(inner.iter().map(raw));
                    if let Some(close) = pairs.get(j) {
                        out.app_groups.push(raw(close));
                    }
                }
            }
            i = j + 1;
            continue;
        }
        let owner = p.code == 330 && rest.is_empty();
        if p.code != handle_code && !owner {
            rest.push(raw(p));
        }
        i += 1;
    }
    (out, rest)
}

/// An entity's groups without its common properties: the `AcDbEntity`
/// marker and the groups [`Common`] holds are left out, before the first
/// other subclass marker (anywhere in a file without markers).
fn entity_groups(rest: &[RawGroup]) -> Vec<RawGroup> {
    let common = |code: i32| {
        matches!(
            code,
            8 | 6 | 62 | 370 | 48 | 60 | 420 | 440 | 380 | 390 | 67
        )
    };
    let mut in_entity = true;
    let mut out = Vec::with_capacity(rest.len());
    for g in rest {
        if g.0 == 100 {
            in_entity = g.1.trim() == "AcDbEntity";
            if in_entity {
                continue;
            }
        } else if in_entity && common(g.0) {
            continue;
        }
        out.push(g.clone());
    }
    out
}

impl Reader {
    fn new(seed: Handle) -> Reader {
        Reader {
            drafting: Drafting::with_tables(Tables::empty(), HandleSeed::starting_at(seed)),
            header: Header::unitless(),
            measurement_read: false,
            header_vars: HashSet::new(),
            layers: HashMap::new(),
            linetypes: HashMap::new(),
            style_files: HashMap::new(),
            styles: HashMap::new(),
            dim_styles: HashMap::new(),
            blocks: HashMap::new(),
            block_records: HashMap::new(),
            used: HashSet::new(),
            clashes: 0,
            continuous: Handle::NONE,
            current_layer: None,
            current_text_style: None,
            current_dim_style: None,
            read: BTreeMap::new(),
            paper_keys: Vec::new(),
            not_read: BTreeMap::new(),
            defects: Vec::new(),
            warnings: Vec::new(),
            warned: HashSet::new(),
            asm_data: HashMap::new(),
            view_layouts: Vec::new(),
            unread_regions: Vec::new(),
            column_texts: Vec::new(),
        }
    }

    /// The bodies of a newer file's data storage section (mitcad#5218):
    /// each data record (`ACDSRECORD`) naming its entity's handle (320)
    /// with bytes (310).
    fn asm_data(&mut self, records: &[Record<'_>]) {
        for r in records.iter().filter(|r| r.kind == "ACDSRECORD") {
            let Some(owner) = r
                .pairs
                .iter()
                .find(|p| p.code == 320)
                .and_then(|p| Handle::parse_hex(p.value.trim()))
            else {
                continue;
            };
            let mut data = Vec::new();
            for p in r.pairs.iter().filter(|p| p.code == 310) {
                match crate::region::sat::hex_bytes(&p.value) {
                    Some(bytes) => data.extend(bytes),
                    None => {
                        data.clear();
                        break;
                    }
                }
            }
            if !data.is_empty() {
                self.asm_data.insert(owner, data);
            }
        }
    }

    fn warn(&mut self, warning: String) {
        if self.warned.insert(warning.clone()) {
            self.warnings.push(warning);
        }
    }

    /// The file's handle for what is read, when it has one and it is not
    /// taken; else a new one from the seed (a handle used twice is
    /// counted).
    fn claim(&mut self, file: Option<Handle>) -> Handle {
        if let Some(h) = file.filter(|h| !h.is_none()) {
            if self.used.insert(h) {
                self.drafting.seed.reserve(h);
                return h;
            }
            self.clashes += 1;
        }
        loop {
            let h = self.drafting.next_handle();
            if self.used.insert(h) {
                return h;
            }
        }
    }

    /// Keeps a record as the file has it, by its handle (group
    /// `handle_code`).
    fn raw_object(&mut self, record: &Record<'_>, handle_code: i32) {
        let handle = self.claim(handle_of(record, handle_code));
        // Its handle is before its first subclass marker: a group of the
        // code after it is its own (a draw order's sort handles, 5,
        // mitcad#6406).
        let own = record.pairs.iter().position(|p| p.code == 100);
        let own = own.unwrap_or(record.pairs.len());
        let groups = record
            .pairs
            .iter()
            .enumerate()
            .filter(|(k, p)| *k >= own || p.code != handle_code)
            .map(|(_, p)| raw(p))
            .collect();
        self.drafting.objects.push(RawObject {
            kind: record.kind.clone(),
            handle,
            groups,
        });
    }

    fn finish(mut self) -> DxfRead {
        // DXF's layer 0 is always there.
        if !self.layers.contains_key("0") {
            self.warn("the file has no layer “0”: it was added".to_string());
            self.layer("0");
        }
        let layer = self
            .current_layer
            .take()
            .and_then(|n| self.layers.get(&key(&n)).copied())
            .or_else(|| self.layers.get("0").copied())
            .unwrap_or(Handle::NONE);
        let text_style = self
            .current_text_style
            .take()
            .and_then(|n| self.styles.get(&key(&n)).copied())
            .or_else(|| self.styles.get("standard").copied())
            .or_else(|| self.drafting.tables.text_styles.handles().next())
            .unwrap_or(Handle::NONE);
        let dim_style = self
            .current_dim_style
            .take()
            .and_then(|n| self.dim_styles.get(&key(&n)).copied())
            .or_else(|| self.dim_styles.get("standard").copied())
            .or_else(|| self.drafting.tables.dim_styles.handles().next())
            .unwrap_or(Handle::NONE);
        let tables = self.drafting.tables_mut();
        tables.current_layer = layer;
        tables.current_text_style = text_style;
        tables.current_dim_style = dim_style;
        if self.clashes > 0 {
            let n = self.clashes;
            self.warnings.push(format!(
                "handles used more than once in the file: {n}; their later owners were given \
                 new handles"
            ));
        }
        // The format's own constraints: read from their stored bytes where
        // MitCad has their form (a `.dwg` drawing's of R2010), else kept
        // raw; MitCad's, read back from its own records (mitcad#5117).
        let version = self
            .header
            .other("$ACADVER")
            .and_then(|v| v.groups.first())
            .map(|g| g.1.clone());
        let native = super::native_constraints::read(&mut self.drafting, version.as_deref());
        for note in native.notes() {
            self.warn(note);
        }
        let kept = super::constraints::FileConstraints::of(&self.drafting)
            .read_note()
            .filter(|_| native.is_empty());
        if let Some(note) = kept {
            self.warn(note);
        }
        let left_out = super::constraints::restore(&mut self.drafting);
        if let Some(note) = super::constraints::left_out_note(left_out) {
            self.warn(note);
        }
        self.drafting.reserve_handles();
        if !self.measurement_read {
            self.header.measurement = Measurement::of(self.header.units.unit);
        }
        // The active layout's UCS (`$PUCS*`, mitcad#4902).
        if let Some(set) = super::write::take_paper_ucs(&mut self.header.others)
            && set != crate::ucs::UcsSet::default()
        {
            self.header.ucs.papers.insert(
                ACTIVE_PAPER.to_string(),
                crate::ucs::PlaceUcs {
                    current: set,
                    previous: Vec::new(),
                },
            );
        }
        self.drafting.header = std::sync::Arc::new(std::mem::take(&mut self.header));
        let layouts = layouts::layouts(&self.drafting, &self.paper_keys);
        // Each paper space view's sheet (mitcad#5226): the layout its
        // extended data names, else the active layout's.
        for (handle, name) in std::mem::take(&mut self.view_layouts) {
            let key = layouts
                .iter()
                .find(|l| !name.is_empty() && l.name.eq_ignore_ascii_case(name.trim()))
                .map_or_else(|| ACTIVE_PAPER.to_string(), |l| l.key.clone());
            if let Some(view) = self.drafting.tables_mut().views.get_mut(handle) {
                view.paper = Some(key);
            }
        }
        // A layout's paper space is the drawing's also when it is empty,
        // so that the layout becomes a sheet (mitcad#5084).
        let papers = &mut self.drafting.papers;
        for layout in &layouts {
            papers.entry(layout.key.clone()).or_default();
        }
        DxfRead {
            drafting: self.drafting,
            read: self.read,
            not_read: self.not_read,
            defects: self.defects,
            warnings: self.warnings,
            handle_clashes: self.clashes,
            layouts,
            unread_regions: self.unread_regions,
        }
    }

    // --- Header, classes and tables -----------------------------------------------

    /// The `HEADER` section (mitcad#4900): each variable (`9 $NAME` and
    /// the groups up to the next) into the drawing's header, kept as the
    /// file has it when MitCad does not use it or its value does not read;
    /// `$HANDSEED` into the seed and the current layer and styles into the
    /// tables. Nothing is converted: the drawing keeps the file's unit.
    fn header(&mut self, pairs: &[Pair]) {
        let mut i = 0;
        while i < pairs.len() {
            if pairs[i].code != 9 {
                i += 1;
                continue;
            }
            let name = pairs[i].value.trim().to_ascii_uppercase();
            let mut end = i + 1;
            while end < pairs.len() && pairs[end].code != 9 {
                end += 1;
            }
            let values = &pairs[i + 1..end];
            i = end;
            let first = values.first().map(|p| p.value.trim().to_string());
            match name.as_str() {
                "$CLAYER" => self.current_layer = first,
                "$TEXTSTYLE" => self.current_text_style = first,
                "$DIMSTYLE" => self.current_dim_style = first,
                // The next handle the file would give out: new ones start
                // there at the least; written back from the seed.
                "$HANDSEED" => {
                    if let Some(seed) = first.as_deref().and_then(Handle::parse_hex)
                        && seed.0 > 0
                    {
                        self.drafting.seed.reserve(Handle(seed.0 - 1));
                    }
                }
                _ => {
                    let groups: Vec<RawGroup> = values.iter().map(raw).collect();
                    let before = self.header.others.len();
                    self.header.read_var(&name, &groups);
                    self.header_vars.insert(name.clone());
                    if name == "$MEASUREMENT" {
                        self.measurement_read = true;
                    }
                    if name == "$INSUNITS" && self.header.others.len() > before {
                        self.warn(format!(
                            "the drawing's unit ($INSUNITS {}) is unknown: read as unitless",
                            first.unwrap_or_default()
                        ));
                    }
                }
            }
        }
    }

    fn classes(&mut self, records: &[Record<'_>]) {
        for record in records.iter().filter(|r| r.kind == "CLASS") {
            let groups = record.pairs.iter().map(raw).collect();
            self.drafting.tables_mut().classes.push(groups);
        }
    }

    /// The tables: line types, layers, text and dimension styles, block
    /// records, named user coordinate systems (mitcad#4902) and named views
    /// (mitcad#5226) as MitCad's tables, in that order; every other record
    /// (the tables' own, `VPORT`, a 3D view, a UCS tilted out of the
    /// plane, `APPID`, the layouts' block records, …) kept as the file has
    /// it. The model space's active view is read from the `*ACTIVE`
    /// viewport, which is kept too.
    fn tables(&mut self, records: &[Record<'_>]) {
        for record in records.iter().filter(|r| r.kind == "STYLE") {
            if let Some(h) = handle_of(record, 5) {
                let file = record.string(3).unwrap_or_default().trim().to_string();
                self.style_files.insert(h, file);
            }
        }
        let mut modelled = vec![false; records.len()];
        let kinds = [
            "LTYPE",
            "LAYER",
            "STYLE",
            "DIMSTYLE",
            "BLOCK_RECORD",
            "UCS",
            "VIEW",
        ];
        for kind in kinds {
            for (i, record) in records.iter().enumerate() {
                if record.kind != kind {
                    continue;
                }
                modelled[i] = match kind {
                    "LTYPE" => self.linetype(record),
                    "LAYER" => self.layer_entry(record),
                    "STYLE" => self.text_style(record),
                    "DIMSTYLE" => self.dim_style(record),
                    "UCS" => self.ucs_entry(record),
                    "VIEW" => self.view_entry(record),
                    _ => self.block_record(record),
                };
            }
        }
        for (record, done) in records.iter().zip(modelled) {
            if !done && record.kind != "ENDTAB" {
                let code = if record.kind == "DIMSTYLE" { 105 } else { 5 };
                self.raw_object(record, code);
            }
        }
        // The model space's active view (mitcad#5226): the first `*ACTIVE`
        // viewport's.
        let active = records
            .iter()
            .find(|r| {
                r.kind == "VPORT" && name_of(r).is_some_and(|n| n.eq_ignore_ascii_case("*ACTIVE"))
            })
            .and_then(|r| {
                let groups: Vec<RawGroup> = r.pairs.iter().map(raw).collect();
                crate::named_views::active_view_of(&groups)
            });
        if active.is_some() {
            self.drafting.tables_mut().active_view = active;
        }
    }

    /// A named view (mitcad#5226); false (kept raw) for a 3D view or one
    /// whose name is taken.
    fn view_entry(&mut self, record: &Record<'_>) -> bool {
        let Some(name) = name_of(record) else {
            return false;
        };
        if self.drafting.tables.views.by_name(&name).is_some() {
            return false;
        }
        let (attached, rest) = split_attached(record.pairs, 5);
        let unit = self.header.units.mm_per_unit().unwrap_or(1.0);
        let Some(read) = NamedView::from_dxf(Handle::NONE, attached, &rest, unit) else {
            return false;
        };
        let mut view = read.view;
        // The handle is claimed only for a view that is read: a raw one
        // claims it as a raw object.
        view.handle = self.claim(handle_of(record, 5));
        if view.paper.is_some() {
            self.view_layouts.push((view.handle, read.layout));
        }
        self.drafting.tables_mut().views.insert(view);
        true
    }

    /// A named user coordinate system (mitcad#4902); false (kept raw) when
    /// it is tilted out of the plane or its name is taken.
    fn ucs_entry(&mut self, record: &Record<'_>) -> bool {
        let Some(name) = name_of(record) else {
            return false;
        };
        if self.drafting.tables.ucss.by_name(&name).is_some() {
            return false;
        }
        let (attached, rest) = split_attached(record.pairs, 5);
        let Some(mut named) = NamedUcs::from_dxf(Handle::NONE, attached, &rest) else {
            return false;
        };
        // The handle is claimed only for a UCS that is read: a raw one
        // claims it as a raw object.
        named.handle = self.claim(handle_of(record, 5));
        self.drafting.tables_mut().ucss.insert(named);
        true
    }

    fn linetype(&mut self, record: &Record<'_>) -> bool {
        let Some(name) = name_of(record) else {
            return false;
        };
        if name.eq_ignore_ascii_case("ByLayer")
            || name.eq_ignore_ascii_case("ByBlock")
            || self.linetypes.contains_key(&key(&name))
        {
            return false;
        }
        let pattern: Vec<f64> = record
            .pairs
            .iter()
            .filter(|p| p.code == 49)
            .filter_map(|p| p.f64().ok())
            .collect();
        let description = record.string(3).unwrap_or_default().trim().to_string();
        let (attached, rest) = split_attached(record.pairs, 5);
        let elements = linetype_elements(&rest, &self.style_files);
        let handle = self.claim(handle_of(record, 5));
        self.linetypes.insert(key(&name), handle);
        if key(&name) == "continuous" {
            self.continuous = handle;
        }
        let linetype = Linetype {
            handle,
            name,
            description,
            pattern,
            elements,
            attached,
        };
        self.drafting.tables_mut().linetypes.insert(linetype);
        true
    }

    /// The `Continuous` line type, added when the file has none.
    fn continuous(&mut self) -> Handle {
        if self.continuous.is_none() {
            let handle = self.claim(None);
            self.drafting.tables_mut().linetypes.insert(Linetype {
                handle,
                name: "Continuous".to_string(),
                description: "Solid line".to_string(),
                pattern: Vec::new(),
                elements: Vec::new(),
                attached: Attached::default(),
            });
            self.linetypes.insert("continuous".to_string(), handle);
            self.continuous = handle;
            self.warn("the file has no line type “Continuous”: it was added".to_string());
        }
        self.continuous
    }

    fn layer_entry(&mut self, record: &Record<'_>) -> bool {
        let Some(name) = name_of(record) else {
            return false;
        };
        if self.layers.contains_key(&key(&name)) {
            return false;
        }
        let index = record.int_or(62, 7).unwrap_or(7);
        let color = match true_color(record) {
            Some(rgb) => rgb,
            None => match u8::try_from(index.unsigned_abs()) {
                Ok(i) if i >= 1 => Color::Index(i),
                _ => Color::Index(7),
            },
        };
        let linetype = match record.string(6).map(str::trim) {
            Some(lt) => match self.linetypes.get(&key(lt)).copied() {
                Some(h) => h,
                None if lt.eq_ignore_ascii_case("Continuous") => self.continuous(),
                None => {
                    self.warn(format!(
                        "the line type “{lt}” is not in the file: its layers are continuous"
                    ));
                    self.continuous()
                }
            },
            None => self.continuous(),
        };
        let flags = record.int_or(70, 0).unwrap_or(0);
        let lineweight = record
            .int_or(370, -3)
            .ok()
            .and_then(Lineweight::from_dxf)
            .filter(|w| !matches!(w, Lineweight::ByLayer | Lineweight::ByBlock))
            .unwrap_or(Lineweight::Default);
        let alpha = match transparency(record) {
            Transparency::Alpha(a) => Some(a),
            _ => None,
        };
        let (attached, rest) = split_attached(record.pairs, 5);
        let plot_style = first(&rest, 390)
            .and_then(Handle::parse_hex)
            .unwrap_or(Handle::NONE);
        let handle = self.claim(handle_of(record, 5));
        self.layers.insert(key(&name), handle);
        let layer = Layer {
            handle,
            name,
            color,
            linetype,
            lineweight,
            alpha,
            off: index < 0,
            frozen: flags & 1 != 0,
            locked: flags & 4 != 0,
            plot: record.int_or(290, 1).unwrap_or(1) != 0,
            description: layer_description(&attached),
            plot_style,
            attached,
        };
        self.drafting.tables_mut().layers.insert(layer);
        true
    }

    fn text_style(&mut self, record: &Record<'_>) -> bool {
        let flags = record.int_or(70, 0).unwrap_or(0);
        // A shape file's entry (70 bit 1), not a text style: kept raw.
        if flags & 1 != 0 {
            return false;
        }
        let Some(name) = name_of(record) else {
            return false;
        };
        if self.styles.contains_key(&key(&name)) {
            return false;
        }
        let (attached, _) = split_attached(record.pairs, 5);
        let handle = self.claim(handle_of(record, 5));
        self.styles.insert(key(&name), handle);
        let style = TextStyle {
            handle,
            name,
            font: record.string(3).unwrap_or_default().trim().to_string(),
            big_font: record.string(4).unwrap_or_default().trim().to_string(),
            height: record.f64_or(40, 0.0).unwrap_or(0.0),
            width_factor: record.f64_or(41, 1.0).unwrap_or(1.0),
            oblique: record.f64_or(50, 0.0).unwrap_or(0.0).to_radians(),
            flags: u8::try_from(record.int_or(71, 0).unwrap_or(0) & 6).unwrap_or(0),
            attached,
        };
        self.drafting.tables_mut().text_styles.insert(style);
        true
    }

    /// A dimension style: the groups MitCad draws with as its fields
    /// (lengths by the drawing's unit), the others in `extra` as the file
    /// has them.
    fn dim_style(&mut self, record: &Record<'_>) -> bool {
        let Some(name) = name_of(record) else {
            return false;
        };
        if self.dim_styles.contains_key(&key(&name)) {
            return false;
        }
        let (attached, rest) = split_attached(record.pairs, 105);
        let text_style = self.styles.get("standard").copied().unwrap_or(Handle::NONE);
        let handle = self.claim(handle_of(record, 105));
        let mut style = DimStyle::iso(handle, &name, text_style);
        style.attached = attached;
        let byte = |g: &RawGroup| u8::try_from(int_of(g)).unwrap_or(0);
        for g in &rest {
            match g.0 {
                2 | 100 => {}
                3 => style.text_format = g.1.clone(),
                40 => style.scale = real_of(g),
                41 => style.arrow_size = real_of(g),
                42 => style.extension_offset = real_of(g),
                43 => style.baseline_spacing = real_of(g),
                44 => style.extension_beyond = real_of(g),
                140 => style.text_height = real_of(g),
                141 => style.center_mark = real_of(g),
                147 => style.text_gap = real_of(g),
                144 => style.length_factor = real_of(g),
                271 => style.decimals = byte(g),
                179 => style.angle_decimals = byte(g),
                77 => style.text_above = byte(g),
                73 => style.text_inside_horizontal = int_of(g) != 0,
                74 => style.text_outside_horizontal = int_of(g) != 0,
                78 => style.zeros = byte(g),
                278 => {
                    if let Some(c) = u32::try_from(int_of(g)).ok().and_then(char::from_u32) {
                        style.decimal_separator = c;
                    }
                }
                340 => {
                    if let Some(h) = Handle::parse_hex(&g.1).filter(|h| !h.is_none()) {
                        style.text_style = h;
                    }
                }
                342 => style.arrow_block = Handle::parse_hex(&g.1).filter(|h| !h.is_none()),
                176 => style.dimension_line_color = color_index(int_of(g)),
                177 => style.extension_line_color = color_index(int_of(g)),
                178 => style.text_color = color_index(int_of(g)),
                371 | 372 => {
                    let weight = Lineweight::from_dxf(int_of(g)).unwrap_or(Lineweight::ByBlock);
                    if g.0 == 371 {
                        style.dimension_line_weight = weight;
                    } else {
                        style.extension_line_weight = weight;
                    }
                }
                code => {
                    if let Ok(code) = u16::try_from(code) {
                        style.extra.insert(code, dxf_value(g.0, &g.1));
                    }
                }
            }
        }
        self.dim_styles.insert(key(&name), handle);
        self.drafting.tables_mut().dim_styles.insert(style);
        true
    }

    /// A block record, kept for its block (the layouts' are kept raw).
    fn block_record(&mut self, record: &Record<'_>) -> bool {
        let Some(name) = name_of(record) else {
            return false;
        };
        if is_layout_block(&name) || self.block_records.contains_key(&key(&name)) {
            return false;
        }
        let (attached, rest) = split_attached(record.pairs, 5);
        let entry = BlockRecord {
            handle: handle_of(record, 5),
            attached,
            groups: rest.into_iter().filter(|g| g.0 != 2).collect(),
            raw: record
                .pairs
                .iter()
                .filter(|p| p.code != 5)
                .map(raw)
                .collect(),
        };
        self.block_records.insert(key(&name), entry);
        true
    }

    /// The layer of this name, made when the file uses it without its
    /// table entry (DXF allows it).
    fn layer(&mut self, name: &str) -> Handle {
        let name = if name.trim().is_empty() {
            "0"
        } else {
            name.trim()
        };
        if let Some(h) = self.layers.get(&key(name)).copied() {
            return h;
        }
        let linetype = self.continuous();
        let handle = self.claim(None);
        self.layers.insert(key(name), handle);
        let layer = Layer {
            handle,
            name: name.to_string(),
            color: Color::Index(7),
            linetype,
            lineweight: Lineweight::Default,
            alpha: None,
            off: false,
            frozen: false,
            locked: false,
            // Dimensions' defining points are on `Defpoints`, which is
            // never plotted (mitcad#4745).
            plot: !name.eq_ignore_ascii_case("defpoints"),
            description: String::new(),
            plot_style: Handle::NONE,
            attached: Attached::default(),
        };
        self.drafting.tables_mut().layers.insert(layer);
        handle
    }

    /// The text style of this name; `Standard` for none or one not in the
    /// file.
    fn style(&mut self, name: Option<&str>) -> Handle {
        match name.map(str::trim).filter(|n| !n.is_empty()) {
            None => self.standard_style(),
            Some(name) => match self.styles.get(&key(name)).copied() {
                Some(h) => h,
                None if key(name) == "standard" => self.standard_style(),
                None => {
                    self.warn(format!(
                        "the text style “{name}” is not in the file: its texts take “Standard”"
                    ));
                    self.standard_style()
                }
            },
        }
    }

    /// The text style `Standard`, added when the file has none.
    fn standard_style(&mut self) -> Handle {
        if let Some(h) = self.styles.get("standard").copied() {
            return h;
        }
        let handle = self.claim(None);
        self.drafting.tables_mut().text_styles.insert(TextStyle {
            handle,
            name: "Standard".to_string(),
            font: String::new(),
            big_font: String::new(),
            height: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            flags: 0,
            attached: Attached::default(),
        });
        self.styles.insert("standard".to_string(), handle);
        self.warn("the file has no text style “Standard”: it was added".to_string());
        handle
    }

    /// The dimension style of this name; `Standard` for none or one not in
    /// the file.
    fn dim_style_named(&mut self, name: Option<&str>) -> Handle {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        if let Some(h) = name.and_then(|n| self.dim_styles.get(&key(n)).copied()) {
            return h;
        }
        if let Some(name) = name.filter(|n| key(n) != "standard") {
            self.warn(format!(
                "the dimension style “{name}” is not in the file: its entities take “Standard”"
            ));
        }
        if let Some(h) = self.dim_styles.get("standard").copied() {
            return h;
        }
        let text_style = self.standard_style();
        let handle = self.claim(None);
        self.drafting
            .tables_mut()
            .dim_styles
            .insert(DimStyle::iso(handle, "Standard", text_style));
        self.dim_styles.insert("standard".to_string(), handle);
        self.warn("the file has no dimension style “Standard”: it was added".to_string());
        handle
    }

    // --- Blocks ---------------------------------------------------------------------

    /// Gives every block its handle first (its block record's, the
    /// file's), so that references in blocks read before the block they
    /// name find it.
    fn declare_blocks(&mut self, records: &[Record<'_>]) {
        for record in records.iter().filter(|r| r.kind == "BLOCK") {
            let Some(name) = name_of(record) else {
                continue;
            };
            if is_layout_block(&name) || self.blocks.contains_key(&key(&name)) {
                continue;
            }
            let (block_attached, _) = split_attached(record.pairs, 5);
            let mut block = match self.block_records.remove(&key(&name)) {
                Some(entry) => {
                    let handle = self.claim(entry.handle);
                    let mut block = BlockDef::new(handle, &name, [0.0, 0.0]);
                    block.begin = self.claim(handle_of(record, 5));
                    block.record = entry.groups;
                    block.attached = entry.attached;
                    block
                }
                // A file without block records (R12): the block's own
                // handle.
                None => {
                    let handle = self.claim(handle_of(record, 5));
                    let mut block = BlockDef::new(handle, &name, [0.0, 0.0]);
                    block.attached = block_attached;
                    block
                }
            };
            self.blocks.insert(key(&name), block.handle);
            block.base = match record.point(10) {
                Ok(p) => [p[0], p[1]],
                Err(_) => [0.0, 0.0],
            };
            let flags = record.int_or(70, 0).unwrap_or(0);
            block.description = record.string(4).unwrap_or_default().trim().to_string();
            // DXF 1 names an external reference's drawing only where 70
            // says it is one (bit 4): a `.dwg`'s other blocks carry a name
            // there too, and their entities are the drawing's own
            // (mitcad#4755).
            block.xref_path = if flags & 4 != 0 {
                record.string(1).unwrap_or_default().trim().to_string()
            } else {
                String::new()
            };
            block.anonymous = flags & 1 != 0 || name.starts_with('*');
            block.attributes = flags & 2 != 0;
            block.overlay = flags & 8 != 0 && !block.xref_path.is_empty();
            self.drafting.tables_mut().blocks.insert(block);
        }
        // Block records without a block: kept as the file has them.
        let mut left: Vec<BlockRecord> = std::mem::take(&mut self.block_records)
            .into_values()
            .collect();
        left.sort_by_key(|r| r.handle);
        for entry in left {
            let handle = self.claim(entry.handle);
            self.drafting.objects.push(RawObject {
                kind: "BLOCK_RECORD".to_string(),
                handle,
                groups: entry.raw,
            });
        }
    }

    fn fill_blocks(&mut self, records: &[Record<'_>]) {
        let mut i = 0;
        while i < records.len() {
            let record = &records[i];
            i += 1;
            if record.kind != "BLOCK" {
                continue;
            }
            let name = record.string(2).unwrap_or_default().trim().to_string();
            let target = if is_layout_block(&name) {
                // A layout's block: its records kept, its entities read
                // into its paper space or the model space (mitcad#4748).
                self.raw_object(record, 5);
                self.layout_target(&name)
            } else {
                match self.blocks.get(&key(&name)).copied() {
                    Some(h) => Target::Block(h),
                    None => {
                        self.raw_object(record, 5);
                        Target::Skipped
                    }
                }
            };
            let start = i;
            while i < records.len() && records[i].kind != "ENDBLK" {
                i += 1;
            }
            self.entities(&records[start..i], target);
            if let Some(end) = records.get(i) {
                match target {
                    Target::Block(block) => {
                        let handle = self.claim(handle_of(end, 5));
                        if let Some(def) = self.drafting.tables_mut().blocks.get_mut(block)
                            && def.end.is_none()
                        {
                            def.end = handle;
                        }
                    }
                    _ => self.raw_object(end, 5),
                }
            }
            // Past ENDBLK.
            i += 1;
        }
    }

    /// Works out the extents of the block references in blocks, a nested
    /// block's before the block that holds it (as many rounds as the
    /// nesting is deep).
    fn place_block_inserts(&mut self) {
        for _ in 0..32 {
            let mut updates: Vec<(Handle, Handle, Option<Rect>)> = Vec::new();
            let tables = &self.drafting.tables;
            for block in tables.blocks.iter() {
                for e in block.entities.iter() {
                    if let EntityKind::Insert(insert) = &e.kind {
                        let extent = tables.insert_extent(insert);
                        if extent != insert.extent {
                            updates.push((block.handle, e.handle, extent));
                        }
                    }
                }
            }
            if updates.is_empty() {
                return;
            }
            let tables = self.drafting.tables_mut();
            for (block, entity, extent) in updates {
                if let Some(block) = tables.blocks.get_mut(block) {
                    block.entities.modify(entity, |e| {
                        if let EntityKind::Insert(insert) = &mut e.kind {
                            insert.extent = extent;
                        }
                    });
                }
            }
        }
        self.warn(
            "block references nest too deep: some are found at their base points".to_string(),
        );
    }

    // --- Objects --------------------------------------------------------------------

    /// The `OBJECTS` section: groups, image definitions, multiline,
    /// multileader and table styles as tables, named as their dictionaries name them; every other
    /// object kept as the file has it.
    fn objects(&mut self, records: &[Record<'_>]) {
        let mut names: HashMap<Handle, String> = HashMap::new();
        for record in records.iter().filter(|r| r.kind == "DICTIONARY") {
            let mut name: Option<&str> = None;
            for p in record.pairs {
                match p.code {
                    3 => name = Some(p.value.trim()),
                    350 | 360 => {
                        if let (Some(n), Some(h)) = (name.take(), Handle::parse_hex(&p.value)) {
                            names.insert(h, n.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        for record in records {
            if record.kind == "DICTIONARYVAR" {
                self.dictionary_var(record, &names);
            }
            let done = match record.kind.as_str() {
                "GROUP" => self.group(record, &names),
                "IMAGEDEF" => self.image_def(record, &names),
                // A PDF underlay's definition (mitcad#5219).
                "PDFDEFINITION" => self.pdf_def(record, &names),
                // The images' frame setting (`IMAGEFRAME`, mitcad#5219);
                // the object is kept and written with the value now.
                "RASTERVARIABLES" => {
                    if let Some(frame) = record
                        .int_or(70, 1)
                        .ok()
                        .and_then(|v| u8::try_from(v).ok())
                        .filter(|v| *v <= 2)
                    {
                        self.header.image_frame = frame;
                    }
                    false
                }
                "MLINESTYLE" => self.mline_style(record),
                "MLEADERSTYLE" => self.mleader_style(record, &names),
                "TABLESTYLE" => self.table_style(record, &names),
                _ => false,
            };
            if !done {
                self.raw_object(record, 5);
            }
        }
    }

    /// A variable of the variable dictionary that the header keeps as a
    /// field: the annotation scale (`CANNOSCALE`) and the model space's
    /// line type scaling (`MSLTSCALE`), where other programs keep them and
    /// the writer writes them (mitcad#5033); the header's own variable, when
    /// the file has it too, stays. The object itself is kept raw.
    fn dictionary_var(&mut self, record: &Record<'_>, names: &HashMap<Handle, String>) {
        let Some(name) = handle_of(record, 5)
            .and_then(|h| names.get(&h))
            .map(|n| n.trim().to_ascii_uppercase())
        else {
            return;
        };
        let Some(value) = record
            .string(1)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
        else {
            return;
        };
        match name.as_str() {
            "CANNOSCALE" if !self.header_vars.contains("$CANNOSCALE") => {
                self.header.cannoscale = value;
            }
            "MSLTSCALE" if !self.header_vars.contains("$MSLTSCALE") => {
                if let Ok(flag) = value.parse::<i64>() {
                    self.header.msltscale = flag != 0;
                }
            }
            _ => {}
        }
    }

    fn group(&mut self, record: &Record<'_>, names: &HashMap<Handle, String>) -> bool {
        let file = handle_of(record, 5);
        let (attached, rest) = split_attached(record.pairs, 5);
        let mut group = Group {
            handle: Handle::NONE,
            name: file
                .and_then(|h| names.get(&h).cloned())
                .unwrap_or_default(),
            description: String::new(),
            unnamed: false,
            selectable: true,
            entities: Vec::new(),
            attached,
        };
        for g in &rest {
            match g.0 {
                300 => group.description = g.1.clone(),
                70 => group.unnamed = int_of(g) != 0,
                71 => group.selectable = int_of(g) != 0,
                340 => group.entities.extend(Handle::parse_hex(&g.1)),
                _ => {}
            }
        }
        group.handle = self.claim(file);
        self.drafting.tables_mut().groups.insert(group);
        true
    }

    fn image_def(&mut self, record: &Record<'_>, names: &HashMap<Handle, String>) -> bool {
        let file = handle_of(record, 5);
        let (attached, rest) = split_attached(record.pairs, 5);
        let path = first(&rest, 1).unwrap_or_default().to_string();
        let name = file
            .and_then(|h| names.get(&h).cloned())
            .unwrap_or_else(|| {
                Path::new(&path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let value = |code: i32| first(&rest, code).and_then(|v| v.trim().parse::<f64>().ok());
        let def = ImageDef {
            handle: self.claim(file),
            name,
            path,
            pixels: [value(10).unwrap_or(0.0), value(20).unwrap_or(0.0)],
            pixel_size: [value(11).unwrap_or(0.0), value(21).unwrap_or(0.0)],
            loaded: value(280).is_none_or(|v| v != 0.0),
            resolution_units: value(281).map_or(0, |v| v as u8),
            found: String::new(),
            attached,
        };
        self.drafting.tables_mut().image_defs.insert(def);
        true
    }

    /// A `PDFDEFINITION` (mitcad#5219): its file and page, named as its
    /// dictionary names it; its page is read from the file later
    /// ([`crate::underlay::load_files`]).
    fn pdf_def(&mut self, record: &Record<'_>, names: &HashMap<Handle, String>) -> bool {
        let file = handle_of(record, 5);
        let (attached, rest) = split_attached(record.pairs, 5);
        let path = first(&rest, 1).unwrap_or_default().to_string();
        let page = first(&rest, 2)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .unwrap_or("1")
            .to_string();
        let name = file
            .and_then(|h| names.get(&h).cloned())
            .unwrap_or_else(|| {
                let stem = Path::new(&path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!("{stem} - {page}")
            });
        let def = crate::styles::PdfDef {
            handle: self.claim(file),
            name,
            path,
            page,
            content: Default::default(),
            attached,
        };
        self.drafting.tables_mut().pdf_defs.insert(def);
        true
    }

    fn mline_style(&mut self, record: &Record<'_>) -> bool {
        let Some(name) = name_of(record) else {
            return false;
        };
        let (attached, rest) = split_attached(record.pairs, 5);
        let mut style = MLineStyle {
            handle: Handle::NONE,
            name,
            description: String::new(),
            flags: 0,
            fill_color: Color::ByLayer,
            start_angle: std::f64::consts::FRAC_PI_2,
            end_angle: std::f64::consts::FRAC_PI_2,
            elements: Vec::new(),
            attached,
        };
        for g in &rest {
            if g.0 == 49 {
                style.elements.push(MLineElement {
                    offset: real_of(g),
                    color: Color::ByLayer,
                    linetype: LinetypeRef::ByLayer,
                });
                continue;
            }
            match (g.0, style.elements.last_mut()) {
                (62, Some(element)) => element.color = color_index(int_of(g)),
                (6, Some(element)) => {
                    let name = g.1.trim();
                    element.linetype = if name.eq_ignore_ascii_case("ByBlock") {
                        LinetypeRef::ByBlock
                    } else {
                        self.linetypes
                            .get(&key(name))
                            .map_or(LinetypeRef::ByLayer, |h| LinetypeRef::Handle(*h))
                    };
                }
                (62, None) => style.fill_color = color_index(int_of(g)),
                (3, None) => style.description = g.1.clone(),
                (70, None) => style.flags = u16::try_from(int_of(g)).unwrap_or(0),
                (51, None) => style.start_angle = real_of(g).to_radians(),
                (52, None) => style.end_angle = real_of(g).to_radians(),
                _ => {}
            }
        }
        style.handle = self.claim(handle_of(record, 5));
        self.drafting.tables_mut().mline_styles.insert(style);
        true
    }

    // --- Entities -------------------------------------------------------------------

    /// Reads a run of entity records into a space or a block, a polyline
    /// with its vertices and a block reference with its attributes.
    fn entities(&mut self, records: &[Record<'_>], target: Target) {
        // Multiline texts' further columns kept as linked texts: read
        // into their first text, not as entities (mitcad#5249).
        let linked = mtext::linked_columns(records);
        let columns: HashSet<usize> = linked.values().flatten().copied().collect();
        let mut i = 0;
        while i < records.len() {
            let record = &records[i];
            i += 1;
            if columns.contains(&(i - 1)) {
                continue;
            }
            if let Some(list) = linked.get(&(i - 1)) {
                self.column_texts = mtext::linked_texts(records, list);
            }
            let follower = match record.kind.as_str() {
                "POLYLINE" => "VERTEX",
                "INSERT" => "ATTRIB",
                // Ends of runs, and what a run's end left over.
                "SEQEND" | "ENDBLK" | "VERTEX" | "ATTRIB" => continue,
                _ => "",
            };
            let start = i;
            if !follower.is_empty() {
                while i < records.len() && records[i].kind == follower {
                    i += 1;
                }
            }
            let followers = &records[start..i];
            let mut seqend = None;
            if !follower.is_empty() && i < records.len() && records[i].kind == "SEQEND" {
                seqend = Some(&records[i]);
                i += 1;
            }
            self.entity(record, followers, seqend, target);
            // Not taken: the text did not read (it is kept as the file has
            // it), and its linked columns are read as texts of their own.
            if !std::mem::take(&mut self.column_texts).is_empty()
                && let Some(list) = linked.get(&(start - 1))
            {
                for &k in list {
                    self.entity(&records[k], &[], None, target);
                }
            }
        }
    }

    /// Reads an entity, or keeps it as the file has it when it is not read
    /// (counted in `not_read` or `defects`).
    fn entity(
        &mut self,
        record: &Record<'_>,
        followers: &[Record<'_>],
        seqend: Option<&Record<'_>>,
        target: Target,
    ) {
        let kind = record.kind.clone();
        if target == Target::Skipped {
            *self
                .not_read
                .entry("block without a record".to_string())
                .or_default() += 1;
            return;
        }
        let target = if target == Target::Model && record.int_or(67, 0).unwrap_or(0) == 1 {
            self.layout_target(ACTIVE_PAPER)
        } else {
            target
        };
        let (mut attached, rest) = split_attached(record.pairs, 5);
        let mut converted = match self.convert(record, followers, &rest) {
            Ok(converted) => {
                *self.read.entry(kind).or_default() += 1;
                converted
            }
            Err(skip) => {
                match skip {
                    Skip::NotRead(what) => *self.not_read.entry(what).or_default() += 1,
                    Skip::Defect(reason) => self.defects.push(Defect {
                        line: record.line,
                        kind,
                        reason,
                    }),
                }
                self.unknown(record, &rest, followers, seqend)
            }
        };
        // A PDF underlay's page layers turned off, MitCad's own extended
        // data (mitcad#5219).
        if let EntityKind::PdfUnderlay(u) = &mut converted {
            u.layers_off = crate::underlay::take_layers_off(&mut attached);
        }
        let mut common = self.common(record);
        common.attached = attached;
        mtext::strip_xdata(&converted, &mut common.attached);
        let handle = self.claim(handle_of(record, 5));
        // A region whose body MitCad cannot read (mitcad#5317): kept as the
        // file has it, drawn as nothing and counted in the import's notes.
        if let EntityKind::Region(region) = &converted
            && region.loops.is_empty()
        {
            self.unread_regions.push(handle);
        }
        let mut entity = entity::Entity::new(handle, common, converted);
        if let Target::Paper(_) = target {
            // A paper space is in paper millimetres (what MitCad cannot
            // move, a region's body or an entity it does not read, stays
            // as the file has it, and is written back so).
            let mm = self.header.units.mm_per_unit().unwrap_or(1.0);
            if mm != 1.0 && mm.is_finite() && mm > 0.0 {
                entity.transform(&Similarity::scaling([0.0, 0.0], mm), false);
            }
        }
        self.drafting.place(&mut entity);
        match target {
            Target::Model => self.drafting.model.push(entity),
            Target::Paper(i) => {
                if let Some(key) = self.paper_keys.get(i).cloned() {
                    self.drafting.papers.entry(key).or_default().push(entity);
                }
            }
            Target::Block(block) => {
                if let Some(def) = self.drafting.tables_mut().blocks.get_mut(block) {
                    def.entities.push(entity);
                }
            }
            Target::Skipped => {}
        }
    }

    /// Where a layout block's entities go: a model space's into the model
    /// space, a paper space's into its own (by the block's name).
    fn layout_target(&mut self, name: &str) -> Target {
        let upper = name.trim().to_ascii_uppercase();
        if upper.starts_with("*MODEL_SPACE") || upper.starts_with("$MODEL_SPACE") {
            return Target::Model;
        }
        // `$PAPER_SPACE` is an older file's name of the active one.
        let key = if upper == "$PAPER_SPACE" {
            ACTIVE_PAPER.to_string()
        } else {
            name.trim().to_string()
        };
        let i = match self
            .paper_keys
            .iter()
            .position(|k| k.eq_ignore_ascii_case(&key))
        {
            Some(i) => i,
            None => {
                self.paper_keys.push(key);
                self.paper_keys.len() - 1
            }
        };
        Target::Paper(i)
    }

    /// An entity kept as the file has it, with the records that follow it.
    fn unknown(
        &mut self,
        record: &Record<'_>,
        rest: &[RawGroup],
        followers: &[Record<'_>],
        seqend: Option<&Record<'_>>,
    ) -> EntityKind {
        let mut kept = Vec::with_capacity(followers.len() + 1);
        for follower in followers.iter().chain(seqend) {
            let handle = self.claim(handle_of(follower, 5));
            kept.push(RawObject {
                kind: follower.kind.clone(),
                handle,
                groups: follower
                    .pairs
                    .iter()
                    .filter(|p| p.code != 5)
                    .map(raw)
                    .collect(),
            });
        }
        EntityKind::Unknown(RawEntity {
            dxf_type: record.kind.clone(),
            groups: entity_groups(rest),
            followers: kept,
        })
    }

    fn common(&mut self, record: &Record<'_>) -> Common {
        let layer = self.layer(record.string(8).unwrap_or("0"));
        let color = true_color(record)
            .unwrap_or_else(|| color_index(record.int_or(62, 256).unwrap_or(256)));
        let linetype = match record.string(6).map(str::trim) {
            None => LinetypeRef::ByLayer,
            Some(n) if n.eq_ignore_ascii_case("ByLayer") || n.is_empty() => LinetypeRef::ByLayer,
            Some(n) if n.eq_ignore_ascii_case("ByBlock") => LinetypeRef::ByBlock,
            Some(n) => match self.linetypes.get(&key(n)).copied() {
                Some(h) => LinetypeRef::Handle(h),
                None => {
                    self.warn(format!(
                        "the line type “{n}” is not in the file: its entities take their layer's"
                    ));
                    LinetypeRef::ByLayer
                }
            },
        };
        let lineweight = record
            .int_or(370, -1)
            .ok()
            .and_then(Lineweight::from_dxf)
            .unwrap_or(Lineweight::ByLayer);
        let linetype_scale = record
            .f64_or(48, 1.0)
            .ok()
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0);
        // DXF 380: 0 by layer, 1 by block, 2 the dictionary's default, 3
        // the plot style name object of 390.
        let plot_style = match (
            record.int_or(380, 0).unwrap_or(0),
            handle_of(record, 390).filter(|h| !h.is_none()),
        ) {
            (1, _) => PlotStyleRef::ByBlock,
            (2, _) => PlotStyleRef::Default,
            (_, Some(h)) => PlotStyleRef::Handle(h),
            _ => PlotStyleRef::ByLayer,
        };
        Common {
            layer,
            color,
            linetype,
            lineweight,
            linetype_scale,
            transparency: transparency(record),
            visible: record.int_or(60, 0).unwrap_or(0) != 1,
            plot_style,
            attached: Attached::default(),
            annotative: None,
            xclip: None,
        }
    }

    /// A point of the drawing's coordinates (WCS), in the file's unit.
    fn wcs(&self, record: &Record<'_>, code: i32) -> Result<P2, Skip> {
        let p = record.point(code)?;
        Ok([p[0], p[1]])
    }

    /// A point of the entity's own coordinates (OCS), in the file's unit.
    fn ocs_point(&self, record: &Record<'_>, code: i32, ocs: Ocs) -> Result<P2, Skip> {
        let p = self.wcs(record, code)?;
        Ok(mirror(p, ocs))
    }

    fn length(&self, record: &Record<'_>, code: i32, default: f64) -> Result<f64, Skip> {
        Ok(record.f64_or(code, default)?)
    }

    fn convert(
        &mut self,
        record: &Record<'_>,
        followers: &[Record<'_>],
        rest: &[RawGroup],
    ) -> Result<EntityKind, Skip> {
        let kind = record.kind.as_str();
        match kind {
            "LINE" => Ok(EntityKind::Line(entity::Line {
                start: self.wcs(record, 10)?,
                end: self.wcs(record, 11)?,
            })),
            "CIRCLE" => {
                let ocs = ocs(record, kind)?;
                let radius = positive(self.length(record, 40, 0.0)?, "radius")?;
                Ok(EntityKind::Circle(entity::Circle {
                    center: self.ocs_point(record, 10, ocs)?,
                    radius,
                }))
            }
            "ARC" => {
                let ocs = ocs(record, kind)?;
                let radius = positive(self.length(record, 40, 0.0)?, "radius")?;
                let start = record.f64_or(50, 0.0)?.to_radians();
                let end = record.f64_or(51, 360.0)?.to_radians();
                let (start_angle, end_angle) = match ocs {
                    Ocs::Flat => (start, end),
                    Ocs::Mirrored => (normal_angle(PI - end), normal_angle(PI - start)),
                };
                Ok(EntityKind::Arc(entity::Arc {
                    center: self.ocs_point(record, 10, ocs)?,
                    radius,
                    start_angle,
                    end_angle,
                }))
            }
            "LWPOLYLINE" => self.lwpolyline(record),
            "POLYLINE" => self.polyline(record, followers),
            "TEXT" => {
                let text = self.text(record, 73)?;
                Ok(EntityKind::Text(text))
            }
            "MTEXT" => self.mtext(record),
            "POINT" => Ok(EntityKind::Point(entity::Point {
                at: self.wcs(record, 10)?,
                angle: record.f64_or(50, 0.0)?.to_radians(),
            })),
            "ELLIPSE" => {
                if ocs(record, kind)? == Ocs::Mirrored {
                    return Err(Skip::NotRead("ELLIPSE seen from below".to_string()));
                }
                let ratio = record.f64_or(40, 1.0)?;
                if ratio <= 0.0 || ratio > 1.0 {
                    return Err(Skip::Defect(format!("an axis ratio of {ratio}")));
                }
                let major_axis = self.wcs(record, 11)?;
                if major_axis == [0.0, 0.0] {
                    return Err(Skip::Defect("no major axis".to_string()));
                }
                Ok(EntityKind::Ellipse(entity::Ellipse {
                    center: self.wcs(record, 10)?,
                    major_axis,
                    ratio,
                    start: record.f64_or(41, 0.0)?,
                    end: record.f64_or(42, TAU)?,
                }))
            }
            "SPLINE" => self.spline(record),
            "XLINE" | "RAY" => {
                let d = record.point(11)?;
                let len = d[0].hypot(d[1]);
                if len == 0.0 {
                    return Err(Skip::Defect("no direction".to_string()));
                }
                let line = InfiniteLine {
                    base: self.wcs(record, 10)?,
                    direction: [d[0] / len, d[1] / len],
                };
                Ok(if kind == "XLINE" {
                    EntityKind::XLine(line)
                } else {
                    EntityKind::Ray(line)
                })
            }
            "INSERT" => self.insert(record, followers),
            "ATTDEF" => self.attdef(record),
            "SOLID" => Ok(EntityKind::Solid(self.solid(record)?)),
            "TRACE" => Ok(EntityKind::Trace(self.solid(record)?)),
            "IMAGE" => self.image(record, rest),
            // A PDF page placed (mitcad#5219).
            "PDFUNDERLAY" => self.pdf_underlay(record, rest),
            "WIPEOUT" => self.wipeout(record),
            "TOLERANCE" => self.tolerance(record),
            "MLINE" => self.mline(record, rest),
            // Its loops from the body the file keeps (mitcad#5218): in the
            // entity's groups, or in a newer file's data storage.
            "REGION" => {
                let stored = record
                    .pairs
                    .iter()
                    .find(|p| p.code == 5)
                    .and_then(|p| Handle::parse_hex(p.value.trim()))
                    .and_then(|h| self.asm_data.get(&h));
                Ok(EntityKind::Region(Region::of_file(
                    entity_groups(rest),
                    stored.map(Vec::as_slice),
                )))
            }
            "VIEWPORT" => self.viewport(record, rest),
            "HATCH" => Ok(EntityKind::Hatch(hatch::hatch(record)?)),
            "3DFACE" | "3DSOLID" | "BODY" | "SURFACE" | "MESH" | "POLYFACE" => {
                Err(Skip::NotRead(format!("{kind} (3D)")))
            }
            // Leaders, multileaders and tables (mitcad#4744).
            "LEADER" => self.leader(record, rest),
            "MULTILEADER" => self.mleader(rest),
            "ACAD_TABLE" => self.acad_table(record, rest),
            // Dimensions (mitcad#4745).
            "DIMENSION" => self.dimension(record, rest),
            "ARC_DIMENSION" => self.arc_dimension(record, rest),
            other => Err(Skip::NotRead(other.to_string())),
        }
    }

    fn lwpolyline(&self, record: &Record<'_>) -> Result<EntityKind, Skip> {
        let ocs = ocs(record, "LWPOLYLINE")?;
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut closed = false;
        let mut width = 0.0;
        let mut linetype_gen = false;
        for pair in record.pairs {
            match pair.code {
                70 => {
                    let flags = pair.int()?;
                    closed = flags & 1 != 0;
                    // Its line type's pattern over the vertices
                    // (mitcad#5221).
                    linetype_gen = flags & 128 != 0;
                }
                43 => width = pair.f64()?,
                10 => vertices.push(Vertex::at([pair.f64()?, 0.0])),
                20 | 40 | 41 | 42 => {
                    let Some(last) = vertices.last_mut() else {
                        return Err(Skip::Defect(format!(
                            "group {} before the first vertex",
                            pair.code
                        )));
                    };
                    let v = pair.f64()?;
                    match pair.code {
                        20 => last.at[1] = v,
                        40 => last.start_width = v,
                        41 => last.end_width = v,
                        _ => last.bulge = v,
                    }
                }
                _ => {}
            }
        }
        let kind = polyline_kind(vertices, closed, width, ocs)?;
        Ok(fitted_polyline(
            kind,
            linetype_gen,
            None,
            Vec::new(),
            Vec::new(),
            ocs,
        ))
    }

    fn polyline(&self, record: &Record<'_>, vertices: &[Record<'_>]) -> Result<EntityKind, Skip> {
        let flags = record.int_or(70, 0)?;
        if flags & 8 != 0 {
            return Err(Skip::NotRead("POLYLINE (3D)".to_string()));
        }
        if flags & (16 | 64) != 0 {
            return Err(Skip::NotRead("POLYLINE (mesh)".to_string()));
        }
        let ocs = ocs(record, "POLYLINE")?;
        let start_width = self.length(record, 40, 0.0)?;
        let end_width = self.length(record, 41, 0.0)?;
        let mut out = Vec::with_capacity(vertices.len());
        // A curve fit's frame (the vertices not made by the fit, 70 bit 1)
        // and a spline fit's (its control points, 70 bit 16), with the
        // tangents of the vertices that have one (70 bit 2, mitcad#5221).
        let curve_fit = flags & 2 != 0;
        let spline_fit = flags & 4 != 0;
        let mut frame: Vec<Vertex> = Vec::new();
        let mut tangents: Vec<Option<f64>> = Vec::new();
        for vertex in vertices {
            let vflags = vertex.int_or(70, 0)?;
            let p = self.wcs(vertex, 10)?;
            let v = Vertex {
                at: p,
                bulge: vertex.f64_or(42, 0.0)?,
                start_width: self.length(vertex, 40, start_width)?,
                end_width: self.length(vertex, 41, end_width)?,
            };
            let tangent = if vflags & 2 != 0 {
                Some(vertex.f64_or(50, 0.0)?.to_radians())
            } else {
                None
            };
            // A spline frame's control point (70 bit 16) is not on the
            // curve.
            if vflags & 16 != 0 {
                if spline_fit {
                    frame.push(Vertex { bulge: 0.0, ..v });
                    tangents.push(tangent);
                }
                continue;
            }
            if curve_fit && vflags & 1 == 0 {
                frame.push(Vertex {
                    bulge: 0.0,
                    ..v.clone()
                });
                tangents.push(tangent);
            } else if !curve_fit && !spline_fit {
                tangents.push(tangent);
            }
            out.push(v);
        }
        let fit = if spline_fit && frame.len() >= 2 {
            Some(if record.int_or(75, 6)? == 5 {
                entity::PolylineFit::Quadratic
            } else {
                entity::PolylineFit::Cubic
            })
        } else if curve_fit && frame.len() >= 2 {
            Some(entity::PolylineFit::Curve)
        } else {
            None
        };
        if fit.is_none() {
            frame.clear();
        }
        let kind = polyline_kind(out, flags & 1 != 0, 0.0, ocs)?;
        Ok(fitted_polyline(
            kind,
            flags & 128 != 0,
            fit,
            frame,
            tangents,
            ocs,
        ))
    }

    /// A single-line text: a `TEXT`'s, an `ATTRIB`'s or an `ATTDEF`'s
    /// (whose vertical alignment is group 74, not 73).
    fn text(&mut self, record: &Record<'_>, valign_code: i32) -> Result<entity::Text, Skip> {
        let ocs = ocs(record, &record.kind)?;
        let height = positive(self.length(record, 40, 0.0)?, "height")?;
        let halign = u8::try_from(record.int_or(72, 0)?).unwrap_or(0);
        let valign = u8::try_from(record.int_or(valign_code, 0)?).unwrap_or(0);
        let align_at = if (halign != 0 || valign != 0) && record.first(11).is_some() {
            Some(self.ocs_point(record, 11, ocs)?)
        } else {
            None
        };
        let mut rotation = record.f64_or(50, 0.0)?.to_radians();
        let mut flags = u8::try_from(record.int_or(71, 0)? & 6).unwrap_or(0);
        if ocs == Ocs::Mirrored {
            rotation = normal_angle(PI - rotation);
            flags ^= 2;
        }
        Ok(entity::Text {
            at: self.ocs_point(record, 10, ocs)?,
            align_at,
            height,
            text: unicode_escapes(record.string(1).unwrap_or_default()),
            rotation,
            width_factor: record.f64_or(41, 1.0)?.clamp(0.01, 100.0),
            oblique: record.f64_or(51, 0.0)?.to_radians(),
            style: self.style(record.string(7)),
            halign,
            valign,
            flags,
        })
    }

    fn spline(&self, record: &Record<'_>) -> Result<EntityKind, Skip> {
        let flags = record.int_or(70, 0)?;
        let degree = u32::try_from(record.int_or(71, 3)?)
            .ok()
            .filter(|d| (1..=25).contains(d))
            .ok_or_else(|| Skip::Defect("a degree outside 1 to 25".to_string()))?;
        let mut knots = Vec::new();
        let mut control: Vec<P2> = Vec::new();
        let mut weights = Vec::new();
        let mut fit: Vec<P2> = Vec::new();
        // A fit spline's end directions and tolerance (mitcad#5220).
        let mut tangents: [Option<P2>; 2] = [None, None];
        let mut fit_tolerance = 0.0;
        for pair in record.pairs {
            match pair.code {
                12 | 13 => tangents[(pair.code - 12) as usize] = Some([pair.f64()?, 0.0]),
                22 | 23 => {
                    if let Some(t) = &mut tangents[(pair.code - 22) as usize] {
                        t[1] = pair.f64()?;
                    }
                }
                44 => fit_tolerance = pair.f64()?,
                40 => knots.push(pair.f64()?),
                41 => weights.push(pair.f64()?),
                10 => control.push([pair.f64()?, 0.0]),
                20 => {
                    if let Some(last) = control.last_mut() {
                        last[1] = pair.f64()?;
                    }
                }
                11 => fit.push([pair.f64()?, 0.0]),
                21 => {
                    if let Some(last) = fit.last_mut() {
                        last[1] = pair.f64()?;
                    }
                }
                _ => {}
            }
        }
        let order = degree as usize + 1;
        if control.is_empty() && fit.len() < 2 {
            return Err(Skip::Defect(
                "neither control points nor fit points".to_string(),
            ));
        }
        if !control.is_empty() {
            if control.len() < order {
                return Err(Skip::Defect(format!(
                    "{} control points for degree {degree}",
                    control.len()
                )));
            }
            if knots.len() != control.len() + order {
                return Err(Skip::Defect(format!(
                    "{} knots for {} control points of degree {degree}",
                    knots.len(),
                    control.len()
                )));
            }
            if !weights.is_empty() && weights.len() != control.len() {
                return Err(Skip::Defect(format!(
                    "{} weights for {} control points",
                    weights.len(),
                    control.len()
                )));
            }
        }
        if weights.iter().all(|w| *w == 1.0) {
            weights.clear();
        }
        // A direction of no length is none.
        let unit = |t: Option<P2>| {
            t.and_then(|t| {
                let l = t[0].hypot(t[1]);
                (l.is_finite() && l > 0.0).then(|| [t[0] / l, t[1] / l])
            })
        };
        let fitted = !fit.is_empty();
        let mut spline = entity::Spline {
            degree,
            knots,
            control,
            weights,
            fit,
            closed: flags & 1 != 0,
            periodic: flags & 2 != 0,
            start_tangent: if fitted { unit(tangents[0]) } else { None },
            end_tangent: if fitted { unit(tangents[1]) } else { None },
            fit_tolerance: if fitted && fit_tolerance.is_finite() {
                fit_tolerance.max(0.0)
            } else {
                0.0
            },
            kinks: Vec::new(),
        };
        // The file keeps no kinks: the corners its knots make at fit
        // points are they (mitcad#5220).
        spline.kinks = crate::spline_edit::kinks_of(&spline);
        Ok(EntityKind::Spline(spline))
    }

    fn insert(&mut self, record: &Record<'_>, attribs: &[Record<'_>]) -> Result<EntityKind, Skip> {
        let ocs = ocs(record, "INSERT")?;
        let name = record.string(2).unwrap_or_default().trim().to_string();
        let Some(block) = self.blocks.get(&key(&name)).copied() else {
            return Err(Skip::Defect(format!(
                "it names the block “{name}”, which the file does not define"
            )));
        };
        let mut scale = [record.f64_or(41, 1.0)?, record.f64_or(42, 1.0)?];
        if scale[0] == 0.0 || scale[1] == 0.0 {
            return Err(Skip::Defect("a scale of 0".to_string()));
        }
        let mut rotation = record.f64_or(50, 0.0)?.to_radians();
        if ocs == Ocs::Mirrored {
            rotation = normal_angle(-rotation);
            scale[0] = -scale[0];
        }
        let columns = u32::try_from(record.int_or(70, 1)?.max(1)).unwrap_or(1);
        let rows = u32::try_from(record.int_or(71, 1)?.max(1)).unwrap_or(1);
        let at = self.ocs_point(record, 10, ocs)?;
        let column_spacing = self.length(record, 44, 0.0)?;
        let row_spacing = self.length(record, 45, 0.0)?;
        // Every attribute read before any handle is taken: a reference
        // that is not read keeps its attributes' handles.
        let mut texts = Vec::with_capacity(attribs.len());
        for attrib in attribs {
            let text = self.text(attrib, 74)?;
            let invisible = attrib.int_or(70, 0)? & 1 != 0;
            texts.push((attrib, text, invisible));
        }
        let mut attributes = Vec::with_capacity(texts.len());
        for (attrib, text, invisible) in texts {
            attributes.push(Attrib {
                handle: self.claim(handle_of(attrib, 5)),
                tag: attrib.string(2).unwrap_or_default().trim().to_string(),
                text: text.text,
                at: text.at,
                height: text.height,
                rotation: text.rotation,
                style: text.style,
                invisible,
            });
        }
        Ok(EntityKind::Insert(Insert {
            block,
            at,
            scale,
            rotation,
            columns,
            rows,
            column_spacing,
            row_spacing,
            attributes,
            extent: None,
        }))
    }

    fn attdef(&mut self, record: &Record<'_>) -> Result<EntityKind, Skip> {
        let text = self.text(record, 74)?;
        // Group 280 is the definition's version and, when there are two,
        // the second locks its place.
        let locks: Vec<&Pair> = record.pairs.iter().filter(|p| p.code == 280).collect();
        let lock_position =
            locks.len() > 1 && locks.last().is_some_and(|p| p.int().unwrap_or(0) != 0);
        Ok(EntityKind::AttDef(Box::new(AttDef {
            text,
            tag: record.string(2).unwrap_or_default().trim().to_string(),
            prompt: record.string(3).unwrap_or_default().to_string(),
            modes: u8::try_from(record.int_or(70, 0)?).unwrap_or(0),
            field_length: u16::try_from(record.int_or(73, 0)?).unwrap_or(0),
            lock_position,
        })))
    }

    fn solid(&self, record: &Record<'_>) -> Result<Solid, Skip> {
        let ocs = ocs(record, &record.kind)?;
        let c = self.ocs_point(record, 12, ocs)?;
        // A triangle's fourth corner is its third.
        let d = if record.first(13).is_some() {
            self.ocs_point(record, 13, ocs)?
        } else {
            c
        };
        Ok(Solid {
            corners: [
                self.ocs_point(record, 10, ocs)?,
                self.ocs_point(record, 11, ocs)?,
                c,
                d,
            ],
            thickness: self.length(record, 39, 0.0)?,
        })
    }

    fn image(&mut self, record: &Record<'_>, rest: &[RawGroup]) -> Result<EntityKind, Skip> {
        if record.point(11)?[2] != 0.0 || record.point(12)?[2] != 0.0 {
            return Err(Skip::NotRead(
                "IMAGE outside the drawing's plane".to_string(),
            ));
        }
        let u = self.wcs(record, 11)?;
        let v = self.wcs(record, 12)?;
        if u == [0.0, 0.0] || v == [0.0, 0.0] {
            return Err(Skip::Defect("a pixel of no size".to_string()));
        }
        let Some(definition) = first(rest, 340).and_then(Handle::parse_hex) else {
            return Err(Skip::Defect("no image definition".to_string()));
        };
        let size = record.point(13)?;
        let mut clip: Vec<P2> = Vec::new();
        for pair in record.pairs {
            match pair.code {
                14 => clip.push([pair.f64()?, 0.0]),
                24 => {
                    if let Some(last) = clip.last_mut() {
                        last[1] = pair.f64()?;
                    }
                }
                _ => {}
            }
        }
        let byte = |v: i64, default: u8| u8::try_from(v).unwrap_or(default);
        Ok(EntityKind::Image(Box::new(Image {
            at: self.wcs(record, 10)?,
            u,
            v,
            size: [size[0], size[1]],
            definition,
            reactor: first(rest, 360)
                .and_then(Handle::parse_hex)
                .unwrap_or(Handle::NONE),
            display: u16::try_from(record.int_or(70, 0)?).unwrap_or(0),
            clipping: record.int_or(280, 0)? != 0,
            brightness: byte(record.int_or(281, 50)?, 50),
            contrast: byte(record.int_or(282, 50)?, 50),
            fade: byte(record.int_or(283, 0)?, 0),
            clip_type: byte(record.int_or(71, 1)?, 1),
            clip,
            clip_inverted: record.int_or(290, 0)? != 0,
        })))
    }

    /// A `PDFUNDERLAY` (mitcad#5219): its definition, place, scales, turn,
    /// flags, contrast, fade and clip boundary (in its own coordinates);
    /// its own coordinates' unit is the file's (its page's size is set when
    /// its file is read, [`crate::underlay::load_files`]).
    fn pdf_underlay(&mut self, record: &Record<'_>, rest: &[RawGroup]) -> Result<EntityKind, Skip> {
        if ocs(record, "PDFUNDERLAY")? == Ocs::Mirrored {
            return Err(Skip::NotRead("PDFUNDERLAY seen from below".to_string()));
        }
        let Some(definition) = first(rest, 340).and_then(Handle::parse_hex) else {
            return Err(Skip::Defect("no underlay definition".to_string()));
        };
        let mut clip: Vec<P2> = Vec::new();
        for pair in record.pairs {
            match pair.code {
                11 => clip.push([pair.f64()?, 0.0]),
                21 => {
                    if let Some(last) = clip.last_mut() {
                        last[1] = pair.f64()?;
                    }
                }
                _ => {}
            }
        }
        let byte = |v: i64, default: u8| u8::try_from(v).unwrap_or(default);
        let scale = [record.f64_or(41, 1.0)?, record.f64_or(42, 1.0)?];
        if !scale.iter().all(|s| s.is_finite() && *s != 0.0) {
            return Err(Skip::Defect("a scale of 0".to_string()));
        }
        Ok(EntityKind::PdfUnderlay(Box::new(PdfUnderlay {
            definition,
            at: self.wcs(record, 10)?,
            scale,
            rotation: record.f64_or(50, 0.0)?.to_radians(),
            flags: byte(record.int_or(280, 2)?, 2),
            contrast: byte(record.int_or(281, 100)?, 100),
            fade: byte(record.int_or(282, 0)?, 0),
            clip,
            layers_off: Vec::new(),
            unit_mm: self
                .header
                .units
                .mm_per_unit()
                .filter(|m| m.is_finite() && *m > 0.0)
                .unwrap_or(1.0),
            page: [0.0, 0.0],
        })))
    }

    /// A `WIPEOUT` (mitcad#4748): an image's frame clipped to its
    /// boundary, the boundary's points in pixels (from the image's top
    /// left, y down) taken to the drawing's coordinates.
    fn wipeout(&mut self, record: &Record<'_>) -> Result<EntityKind, Skip> {
        if record.point(11)?[2] != 0.0 || record.point(12)?[2] != 0.0 {
            return Err(Skip::NotRead(
                "WIPEOUT outside the drawing's plane".to_string(),
            ));
        }
        let at = self.wcs(record, 10)?;
        let u = self.wcs(record, 11)?;
        let v = self.wcs(record, 12)?;
        let size = record.point(13)?;
        let rows = if size[1] > 0.0 { size[1] } else { 1.0 };
        let mut pixels: Vec<P2> = Vec::new();
        for pair in record.pairs {
            match pair.code {
                14 => pixels.push([pair.f64()?, 0.0]),
                24 => {
                    if let Some(last) = pixels.last_mut() {
                        last[1] = pair.f64()?;
                    }
                }
                _ => {}
            }
        }
        // A rectangle by two corners.
        if record.int_or(71, 2)? == 1 && pixels.len() == 2 {
            let (a, b) = (pixels[0], pixels[1]);
            pixels = vec![a, [b[0], a[1]], b, [a[0], b[1]]];
        }
        if pixels.len() > 1 && pixels.first() == pixels.last() {
            pixels.pop();
        }
        if pixels.len() < 3 {
            return Err(Skip::Defect(
                "a boundary of fewer than three points".to_string(),
            ));
        }
        let boundary = pixels
            .iter()
            .map(|p| {
                let (a, b) = (p[0] + 0.5, rows - 0.5 - p[1]);
                [at[0] + u[0] * a + v[0] * b, at[1] + u[1] * a + v[1] * b]
            })
            .collect();
        // Its frame, kept when turned or larger than its boundary's box,
        // and whether it is clipped to its boundary (mitcad#5316; on
        // when the file does not say).
        let columns = if size[0] > 0.0 { size[0] } else { 1.0 };
        let mut w = entity::Wipeout::new(boundary);
        w.clipping = record.int_or(280, 1)? != 0;
        w.set_frame(entity::WipeoutFrame {
            at,
            u: [u[0] * columns, u[1] * columns],
            v: [v[0] * rows, v[1] * rows],
        });
        Ok(EntityKind::Wipeout(w))
    }

    fn tolerance(&mut self, record: &Record<'_>) -> Result<EntityKind, Skip> {
        if ocs(record, "TOLERANCE")? == Ocs::Mirrored {
            return Err(Skip::NotRead("TOLERANCE seen from below".to_string()));
        }
        let d = record.point(11)?;
        let len = d[0].hypot(d[1]);
        let direction = if len > 0.0 {
            [d[0] / len, d[1] / len]
        } else {
            [1.0, 0.0]
        };
        let at = self.wcs(record, 10)?;
        Ok(EntityKind::Tolerance(Tolerance {
            at,
            text: record.string(1).unwrap_or_default().to_string(),
            direction,
            style: self.dim_style_named(record.string(3)),
            extent: None,
        }))
    }

    fn mline(&mut self, record: &Record<'_>, rest: &[RawGroup]) -> Result<EntityKind, Skip> {
        // Its points are the drawing's; only a tilted one is not read.
        ocs(record, "MLINE")?;
        let mut start: P2 = [0.0, 0.0];
        let mut vertices: Vec<MLineVertex> = Vec::new();
        for pair in record.pairs {
            match pair.code {
                10 => start[0] = pair.f64()?,
                20 => start[1] = pair.f64()?,
                11 => vertices.push(MLineVertex {
                    at: [pair.f64()?, 0.0],
                    direction: [1.0, 0.0],
                    miter: [0.0, 1.0],
                    elements: Vec::new(),
                }),
                21 | 12 | 22 | 13 | 23 | 74 | 41 | 42 => {
                    let Some(last) = vertices.last_mut() else {
                        return Err(Skip::Defect(format!(
                            "group {} before the first vertex",
                            pair.code
                        )));
                    };
                    match pair.code {
                        21 => last.at[1] = pair.f64()?,
                        12 => last.direction[0] = pair.f64()?,
                        22 => last.direction[1] = pair.f64()?,
                        13 => last.miter[0] = pair.f64()?,
                        23 => last.miter[1] = pair.f64()?,
                        74 => last.elements.push(MLineParams::default()),
                        code => {
                            let v = pair.f64()?;
                            let Some(element) = last.elements.last_mut() else {
                                return Err(Skip::Defect(format!(
                                    "group {code} before its element's count"
                                )));
                            };
                            if code == 41 {
                                element.params.push(v);
                            } else {
                                element.fill.push(v);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if vertices.is_empty() {
            return Err(Skip::Defect("no vertices".to_string()));
        }
        Ok(EntityKind::MLine(MLine {
            style: first(rest, 340)
                .and_then(Handle::parse_hex)
                .unwrap_or(Handle::NONE),
            scale: record.f64_or(40, 1.0)?,
            justification: u8::try_from(record.int_or(70, 0)?).unwrap_or(0),
            flags: u8::try_from(record.int_or(71, 0)?).unwrap_or(0),
            start,
            vertices,
        }))
    }

    fn viewport(&mut self, record: &Record<'_>, rest: &[RawGroup]) -> Result<EntityKind, Skip> {
        let direction = record.point(16)?;
        let view_direction = if direction == [0.0, 0.0, 0.0] {
            [0.0, 0.0, 1.0]
        } else {
            direction
        };
        let target = record.point(17)?;
        const TAKEN: [i32; 21] = [
            10, 20, 30, 40, 41, 68, 69, 12, 22, 45, 51, 16, 26, 36, 17, 27, 37, 90, 331, 340, 100,
        ];
        Ok(EntityKind::Viewport(Box::new(Viewport {
            center: self.wcs(record, 10)?,
            width: self.length(record, 40, 0.0)?,
            height: self.length(record, 41, 0.0)?,
            id: u32::try_from(record.int_or(69, 0)?).unwrap_or(0),
            status: i16::try_from(record.int_or(68, 0)?).unwrap_or(0),
            view_center: self.wcs(record, 12)?,
            view_height: self.length(record, 45, 0.0)?,
            twist: record.f64_or(51, 0.0)?.to_radians(),
            view_direction,
            view_target: target,
            flags: u32::try_from(record.int_or(90, 0)?).unwrap_or(0),
            frozen_layers: rest
                .iter()
                .filter(|g| g.0 == 331)
                .filter_map(|g| Handle::parse_hex(&g.1))
                .collect(),
            clip: first(rest, 340).and_then(Handle::parse_hex),
            extra: entity_groups(rest)
                .into_iter()
                .filter(|g| !TAKEN.contains(&g.0))
                .collect(),
        })))
    }
}

/// The paper and model space blocks of a file (`*Model_Space`,
/// `*Paper_Space`, `*Paper_Space0`, …, R12's `$MODEL_SPACE`): layouts,
/// not blocks.
fn is_layout_block(name: &str) -> bool {
    let n = name.trim().to_ascii_uppercase();
    n.starts_with("*MODEL_SPACE")
        || n.starts_with("*PAPER_SPACE")
        || n.starts_with("$MODEL_SPACE")
        || n.starts_with("$PAPER_SPACE")
}

fn ocs(record: &Record<'_>, kind: &str) -> Result<Ocs, Skip> {
    let n = [
        record.f64_or(210, 0.0)?,
        record.f64_or(220, 0.0)?,
        record.f64_or(230, 1.0)?,
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len == 0.0 {
        return Err(Skip::Defect(
            "an extrusion direction of length 0".to_string(),
        ));
    }
    let tilt = (n[0] * n[0] + n[1] * n[1]).sqrt() / len;
    if tilt > 1e-9 {
        return Err(Skip::NotRead(format!("{kind} outside the drawing's plane")));
    }
    Ok(if n[2] > 0.0 { Ocs::Flat } else { Ocs::Mirrored })
}

fn mirror(p: P2, ocs: Ocs) -> P2 {
    match ocs {
        Ocs::Flat => p,
        Ocs::Mirrored => [-p[0], p[1]],
    }
}

/// An angle in [0, 2π).
fn normal_angle(a: f64) -> f64 {
    let a = a.rem_euclid(TAU);
    if a >= TAU { 0.0 } else { a }
}

fn positive(v: f64, what: &str) -> Result<f64, Skip> {
    if v > 0.0 {
        Ok(v)
    } else {
        Err(Skip::Defect(format!("a {what} of {v}")))
    }
}

fn polyline_kind(
    mut vertices: Vec<Vertex>,
    closed: bool,
    width: f64,
    ocs: Ocs,
) -> Result<EntityKind, Skip> {
    if vertices.is_empty() {
        return Err(Skip::Defect("no vertices".to_string()));
    }
    if ocs == Ocs::Mirrored {
        for v in &mut vertices {
            v.at = mirror(v.at, ocs);
            v.bulge = -v.bulge;
        }
    }
    Ok(EntityKind::Polyline(entity::Polyline {
        vertices,
        closed,
        width,
        linetype_gen: false,
        curve: None,
    }))
}

/// A polyline read with its line type generation, and a fitted one's
/// frame and its vertices' tangents (mitcad#5221), mirrored as its
/// vertices are.
fn fitted_polyline(
    mut kind: EntityKind,
    linetype_gen: bool,
    fit: Option<entity::PolylineFit>,
    mut frame: Vec<Vertex>,
    mut tangents: Vec<Option<f64>>,
    ocs: Ocs,
) -> EntityKind {
    let EntityKind::Polyline(p) = &mut kind else {
        return kind;
    };
    p.linetype_gen = linetype_gen;
    if ocs == Ocs::Mirrored {
        for v in &mut frame {
            v.at = mirror(v.at, ocs);
            v.bulge = -v.bulge;
        }
        for t in tangents.iter_mut().flatten() {
            *t = normal_angle(PI - *t);
        }
    }
    if tangents.iter().all(Option::is_none) {
        tangents.clear();
    }
    if fit.is_some() || !tangents.is_empty() {
        p.curve = Some(Box::new(entity::PolylineCurve {
            fit,
            frame,
            tangents,
        }));
    }
    kind
}

/// DXF 420: a true colour as 0x00RRGGBB.
fn true_color(record: &Record<'_>) -> Option<Color> {
    let v = record.int_or(420, -1).ok().filter(|v| *v >= 0)?;
    let v = u32::try_from(v).ok()?;
    Some(Color::Rgb([
        ((v >> 16) & 0xFF) as u8,
        ((v >> 8) & 0xFF) as u8,
        (v & 0xFF) as u8,
    ]))
}

/// DXF 440: 0x02000000 with an alpha in the low byte; 0x01000000 by block;
/// none or anything else by layer.
fn transparency(record: &Record<'_>) -> Transparency {
    let value = record.int_or(440, -1).ok();
    match value.and_then(|v| u32::try_from(v).ok()) {
        Some(v) if v & 0x0200_0000 != 0 => Transparency::Alpha((v & 0xFF) as u8),
        Some(v) if v & 0x0100_0000 != 0 => Transparency::ByBlock,
        _ => Transparency::ByLayer,
    }
}

// Leaders, multileaders, tables and their styles (mitcad#4744).
mod annotation;

// Dimensions (mitcad#4745).
mod dimension;

// Multiline texts' masks, columns and spacing (mitcad#5222).
mod mtext;
