// SPDX-License-Identifier: MIT
//! Tables (`ACAD_TABLE`) and table styles (`TABLESTYLE`) from their DXF
//! groups (mitcad#4877), each in the layout [`crate::to_dxf`]'s `table`
//! reads back to the same groups:
//!
//! - a table: its block reference's part (place, scale, rotation,
//!   extrusion), then up to R2007 its direction, rows and columns and
//!   each cell (its type, flags, merged and autofit bits, spans, rotation,
//!   a text cell's text before R2007 when it has no field, and its
//!   field's handle, NULL for none, a block cell's block scale and
//!   attribute values, its overrides of its style: alignment, fill, colors,
//!   text style, text height and each border's color, line weight and
//!   visibility, the text style's handle after the cell's own), then the
//!   whole table's overrides of its style and of its borders' colors,
//!   line weights and visibility (their text styles' handles after the
//!   cells'); in R2007 a text cell's text as a typed value (a
//!   string's, or for a field's cell the text it shows with no data) and
//!   each text cell's field handle; from R2010 a table content (columns
//!   with their widths, rows with their heights and cells, each cell's one
//!   content a value, a field or a block with its attribute values, the
//!   fields listed again after the rows, the merged ranges from the cells'
//!   spans, the style), a cell's overrides of its alignment, color, text
//!   style and height in its content's format, those of its fill and
//!   borders in its own cell style;
//! - a table style: up to R2007 its description, flow, flags, margins,
//!   whether its title and header are left out and its three rows (data,
//!   title, header: text style, height, alignment, colors, fill, six
//!   borders, from R2007 the data type, unit and format); from R2010 the
//!   table's own cell style (with the margins and the flow) and three
//!   cell styles (`_TITLE`, `_HEADER`, `_DATA`).
//!
//! The layouts of table styles, and of R2007's tables, are those of the
//! format's own drawings of each version, checked field by field to their
//! data's end (of a cell's overrides an alignment's only: the others and
//! the whole table's are the specification's, mitcad#6522). No drawing
//! read holds a table of R2004 or of R2010 and later; a strict reader
//! opened the files with the tables laid out here of all of them
//! (mitcad#6601), a table of R2010 and later with its block reference's
//! part, a cell's alignment a bit short in R2004 too.
//!
//! In R2007 a cell that overrides a border says so twice: in its flags
//! (91) and in its edges with overrides (172), and the cell across the
//! border names the edge as well, there as a virtual one (178)
//! ([`shared_edges`]).
//!
//! A row's group the style's row lacks is taken from the groups before its
//! rows, where the drafting crate's writer puts the groups it keeps
//! beside the rows (its `extra`), else its default. The whole table's
//! overrides are not written from R2010 on, and the warnings say so; a
//! table style's left-out title and header have no field there. A table
//! needs a row and a column, else it is left out.

use crate::Version;
use crate::fixture::ObjectWriter;
use crate::to_dxf::table::{
    BACKGROUND, BORDER_COLOR, BORDER_INVISIBLE, BORDER_WEIGHT, BOTTOM_UP, FORMAT_OVERRIDES,
    HEADER_LEFT_OUT, VALUE_FLAG,
};

use super::common::{cmc, color_of, tv};
use super::{Cx, Gs, Rec, hex_handle};

/// A cell's borders' overrides: the flags' bits of each border's color,
/// line weight and visibility, and their DXF codes; top, right, bottom,
/// left (as the reader reads them).
const CELL_BORDERS: [(i64, i64, i64, [i32; 3]); 4] = [
    (0x40, 0x400, 0x4000, [69, 279, 289]),
    (0x80, 0x800, 0x8000, [65, 275, 285]),
    (0x100, 0x1000, 0x10000, [66, 276, 286]),
    (0x200, 0x2000, 0x20000, [68, 278, 288]),
];

/// How a value of the whole table's overrides is stored.
#[derive(Clone, Copy)]
enum Kind {
    Bit,
    Short,
    Double,
    Color,
    /// A text style: its handle follows the cells' handles.
    Style,
}

/// The whole table's overrides of its style, in the flags' order: each
/// flag's bit, how its value is stored and its DXF code (as the reader
/// reads them). The header's left-out flag (281, [`HEADER_LEFT_OUT`])
/// follows the title's and has no value.
const TABLE_OVERRIDES: [(i64, Kind, i32); 22] = [
    (0x1, Kind::Bit, 280),
    (0x4, Kind::Short, 70),
    (0x8, Kind::Double, 40),
    (0x10, Kind::Double, 41),
    (0x20, Kind::Color, 64),
    (0x40, Kind::Color, 64),
    (0x80, Kind::Color, 64),
    (0x100, Kind::Bit, 283),
    (0x200, Kind::Bit, 283),
    (0x400, Kind::Bit, 283),
    (0x800, Kind::Color, 63),
    (0x1000, Kind::Color, 63),
    (0x2000, Kind::Color, 63),
    (0x4000, Kind::Short, 170),
    (0x8000, Kind::Short, 170),
    (0x10000, Kind::Short, 170),
    (0x20000, Kind::Style, 7),
    (0x40000, Kind::Style, 7),
    (0x80000, Kind::Style, 7),
    (0x100000, Kind::Double, 140),
    (0x200000, Kind::Double, 140),
    (0x400000, Kind::Double, 140),
];

/// The DXF codes of the whole table's borders' colors, by each flag's bit
/// from the lowest (of the title, the header and the data in turn).
const BORDER_COLORS: [i32; 6] = [64, 65, 66, 63, 68, 69];

type Color = (i16, Option<u32>);

/// A cell's overrides of its style: alignment (0x01), fill shown (0x02),
/// fill color (0x04), text color (0x08), text style (0x10), text height
/// (0x20) and its borders' ([`CELL_BORDERS`]).
const OVERRIDES: i64 = 0x3_FFFF;

/// The overrides of the fill: whether it is shown and its color.
const FILL_OVERRIDES: i64 = 0x02 | 0x04;

/// A cell's overrides as its groups give them.
#[derive(Clone, Debug, Default)]
struct Overrides {
    flags: i64,
    edge: i64,
    alignment: i64,
    filled: bool,
    fill: Color,
    color: Color,
    text_style: String,
    height: f64,
    /// Each border's color, line weight and visibility, as
    /// [`CELL_BORDERS`] orders them.
    borders: [(Color, i64, i64); 4],
}

/// A value of the whole table's overrides, as it is written.
#[derive(Clone, Debug)]
enum Item {
    Bit(bool),
    Short(i64),
    Double(f64),
    Color(Color),
    Style(String),
}

/// The whole table's overrides as its groups give them: of its style
/// (93) and of its borders' colors (94), line weights (95) and visibility
/// (96), each with its flags and its values in the flags' order, or none.
#[derive(Clone, Debug, Default)]
struct TableOverrides {
    blocks: [Option<(i64, Vec<Item>)>; 4],
}

impl TableOverrides {
    fn any(&self) -> bool {
        self.blocks.iter().any(Option::is_some)
    }
}

/// Groups read one after another.
struct Cursor<'a> {
    g: &'a [(i32, String)],
    k: usize,
}

impl<'a> Cursor<'a> {
    fn peek(&self, code: i32) -> bool {
        self.g.get(self.k).is_some_and(|g| g.0 == code)
    }

    /// The next group's value when it has this code.
    fn take(&mut self, code: i32) -> Option<&'a str> {
        let g: &'a [(i32, String)] = self.g;
        let (c, v) = g.get(self.k)?;
        if *c != code {
            return None;
        }
        self.k += 1;
        Some(v.as_str())
    }

    fn int(&mut self, code: i32) -> i64 {
        self.take(code)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    }

    fn real(&mut self, code: i32) -> f64 {
        self.take(code)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0.0)
    }

    /// A color: its index, then its true color (the code + 358) if next.
    fn color(&mut self, code: i32) -> Color {
        let index = self.int(code).clamp(-256, 257) as i16;
        let rgb = self
            .take(code + 358)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .map(|c| c as u32 & 0xff_ffff);
        (index, rgb)
    }

    fn item(&mut self, kind: Kind, code: i32) -> Item {
        match kind {
            Kind::Bit => Item::Bit(self.int(code) != 0),
            Kind::Short => Item::Short(self.int(code)),
            Kind::Double => Item::Double(self.real(code)),
            Kind::Color => Item::Color(self.color(code)),
            Kind::Style => Item::Style(self.take(code).unwrap_or_default().to_string()),
        }
    }
}

/// The whole table's overrides from the table's groups before its cells,
/// from its 93 on, as the reader writes them.
fn table_overrides(head: Gs) -> TableOverrides {
    let mut out = TableOverrides::default();
    let Some(start) = head.0.iter().position(|g| g.0 == 93) else {
        return out;
    };
    let mut c = Cursor {
        g: head.0,
        k: start,
    };
    let mut flags = c.int(93);
    // The header is left out by its flag alone (mitcad#6601): it is set
    // where the groups say so (281), and no value is written for it.
    let header = i64::from(HEADER_LEFT_OUT);
    let mut after_title = Cursor { g: c.g, k: c.k };
    if flags & 0x1 != 0 {
        after_title.int(280);
    }
    if after_title.peek(281) {
        flags &= !header;
        if after_title.int(281) != 0 {
            flags |= header;
        }
    }
    if flags != 0 {
        let mut items = Vec::new();
        for (k, (bit, kind, code)) in TABLE_OVERRIDES.into_iter().enumerate() {
            if flags & bit != 0 {
                items.push(c.item(kind, code));
            }
            if k == 0 {
                c.take(281);
            }
        }
        out.blocks[0] = Some((flags, items));
    } else {
        c.take(281);
    }
    for (b, (marker, first)) in [(94, 0), (95, 274), (96, 284)].into_iter().enumerate() {
        if !c.peek(marker) {
            continue;
        }
        let flags = c.int(marker);
        let mut items = Vec::new();
        for k in 0..18usize {
            if flags & (1 << k) == 0 {
                continue;
            }
            items.push(if marker == 94 {
                Item::Color(c.color(BORDER_COLORS[k % 6]))
            } else {
                Item::Short(c.int(first + (k % 6) as i32))
            });
        }
        out.blocks[b + 1] = Some((flags, items));
    }
    out
}

/// A cell as its groups give it.
#[derive(Clone, Debug)]
struct Cell {
    kind: i64,
    flags: i64,
    merged: bool,
    autofit: bool,
    /// DXF 175 and 176 as they are.
    span: [i64; 2],
    rotation: f64,
    text: String,
    field: u64,
    block: u64,
    block_scale: f64,
    /// Each attribute definition's handle, index and value.
    attdefs: Vec<(u64, i64, String)>,
    overrides: Overrides,
}

impl Default for Cell {
    fn default() -> Cell {
        Cell {
            kind: 1,
            flags: 0,
            merged: false,
            autofit: false,
            span: [0, 0],
            rotation: 0.0,
            text: String::new(),
            field: 0,
            block: 0,
            block_scale: 1.0,
            attdefs: Vec::new(),
            overrides: Overrides::default(),
        }
    }
}

/// A table as its groups give it.
struct Table {
    style: u64,
    block_name: String,
    block: u64,
    direction: [f64; 3],
    value_flag: i64,
    heights: Vec<f64>,
    widths: Vec<f64>,
    /// Row by row, as many as the rows and columns hold.
    cells: Vec<Cell>,
    overrides: TableOverrides,
}

/// A cell from its groups (from its 171 to the next): its own, then those
/// of a typed value (301 `CELL_VALUE` to 304 `ACVALUE_END`), whose text is
/// taken where the cell has none of its own.
fn cell(groups: &[(i32, String)]) -> Cell {
    let mut own: Vec<(i32, String)> = Vec::new();
    let mut value: Vec<(i32, String)> = Vec::new();
    let mut in_value = false;
    for (code, v) in groups {
        if *code == 301 && v.trim() == "CELL_VALUE" {
            in_value = true;
            continue;
        }
        if in_value {
            if *code == 304 {
                in_value = false;
            } else {
                value.push((*code, v.clone()));
            }
            continue;
        }
        own.push((*code, v.clone()));
    }
    let g = Gs(&own);
    let mut c = Cell {
        kind: g.id(171, 1),
        flags: g.id(172, 0),
        merged: g.id(173, 0) != 0,
        autofit: g.id(174, 0) != 0,
        span: [g.id(175, 0), g.id(176, 0)],
        rotation: g.fd(145, 0.0),
        field: g.h(344),
        block: g.h(340),
        block_scale: g.fd(144, 1.0),
        ..Cell::default()
    };
    // The text: its pieces (2), then its last (1).
    let mut pieces = String::new();
    let mut text: Option<String> = None;
    for (code, v) in &own {
        match code {
            2 if text.is_none() => pieces.push_str(v),
            1 if text.is_none() => {
                pieces.push_str(v);
                text = Some(std::mem::take(&mut pieces));
            }
            _ => {}
        }
    }
    c.text = text.unwrap_or_else(|| {
        let v = Gs(&value);
        match v.s(302).filter(|s| !s.is_empty()) {
            Some(shown) => shown.to_string(),
            None => v.text(1),
        }
    });
    // The attribute values: a count (179), then an index (179) and a value
    // (300) each; their definitions (331).
    let handles: Vec<u64> = g.all(331).into_iter().map(hex_handle).collect();
    let indices: Vec<i64> = g
        .all(179)
        .into_iter()
        .skip(1)
        .map(|s| s.trim().parse::<i64>().unwrap_or(0))
        .collect();
    let values = g.all(300);
    for (k, h) in handles.into_iter().enumerate() {
        let index = indices.get(k).copied().unwrap_or(k as i64);
        let value = values.get(k).map_or_else(String::new, |s| s.to_string());
        c.attdefs.push((h, index, value));
    }
    let mut flags = g.id(91, 0) & OVERRIDES;
    let text_style = g.text(7);
    if text_style.is_empty() {
        flags &= !0x10;
    }
    let edge = g.id(178, 0);
    if flags != 0 || edge != 0 {
        let mut borders = [((0, None), 0, 0); 4];
        for (b, (_, _, _, [color, weight, visible])) in borders.iter_mut().zip(CELL_BORDERS) {
            *b = (color_of(g, color, 0), g.id(weight, 0), g.id(visible, 0));
        }
        c.overrides = Overrides {
            flags,
            edge,
            alignment: g.id(170, 1),
            filled: g.id(283, 0) != 0,
            fill: color_of(g, 63, 7),
            color: color_of(g, 64, 0),
            text_style,
            height: g.fd(140, 0.0),
            borders,
        };
    }
    c
}

/// The edges of a cell in [`CELL_BORDERS`]' order: each one's bit in the
/// cell's edges (172 and 178), and the cell across it by rows and columns.
const CELL_EDGES: [(i64, isize, isize); 4] = [(1, -1, 0), (2, 0, 1), (4, 1, 0), (8, 0, -1)];

/// Which of a cell's edges its flags override (91), by their bits.
fn overridden_edges(flags: i64) -> i64 {
    CELL_BORDERS
        .iter()
        .zip(CELL_EDGES)
        .filter(|((color, weight, visible, _), _)| flags & (color | weight | visible) != 0)
        .map(|(_, (bit, _, _))| bit)
        .sum()
}

/// The edges with overrides as R2007's cells name them (mitcad#6601), per
/// the specification: a cell's 172 has the edges it overrides, and as the
/// edge between two cells is both cells', the other cell's 172 has it too,
/// where it is a virtual edge (178) with its values in the first. An edge
/// both cells override is each one's own; one the groups give as virtual
/// stays so.
fn shared_edges(cells: &mut [Cell], rows: usize, columns: usize) {
    let own: Vec<i64> = cells
        .iter()
        .map(|c| overridden_edges(c.overrides.flags) & !c.overrides.edge)
        .collect();
    for (k, edges) in own.iter().enumerate() {
        cells[k].flags |= edges;
        for (n, (bit, down, across)) in CELL_EDGES.into_iter().enumerate() {
            if edges & bit == 0 {
                continue;
            }
            let Some(row) = (k / columns).checked_add_signed(down) else {
                continue;
            };
            let Some(column) = (k % columns).checked_add_signed(across) else {
                continue;
            };
            if row >= rows || column >= columns {
                continue;
            }
            // The same edge from the other side.
            let theirs = CELL_EDGES[(n + 2) % 4].0;
            let other = row * columns + column;
            if own[other] & theirs == 0 {
                cells[other].flags |= theirs;
                cells[other].overrides.edge |= theirs;
            }
        }
    }
}

/// A table from its groups; None without its `AcDbTable` groups, a row or
/// a column.
fn parse(all: Gs) -> Option<Table> {
    let t = all.sub("AcDbTable");
    if t.0.is_empty() {
        return None;
    }
    let b = all.sub("AcDbBlockReference");
    let first = t.0.iter().position(|g| g.0 == 171).unwrap_or(t.0.len());
    let head = Gs(&t.0[..first]);
    let heights = head.allf(141);
    let widths = head.allf(142);
    if heights.is_empty() || widths.is_empty() {
        return None;
    }
    let mut cells: Vec<Cell> = Vec::new();
    let mut k = first;
    while k < t.0.len() {
        let end = t.0[k + 1..]
            .iter()
            .position(|g| g.0 == 171)
            .map_or(t.0.len(), |p| k + 1 + p);
        cells.push(cell(&t.0[k..end]));
        k = end;
    }
    cells.resize_with(heights.len() * widths.len(), Cell::default);
    let direction = head.p3_or(11, [1.0, 0.0, 0.0]);
    Some(Table {
        style: head.h(342),
        block_name: b.text(2),
        block: head.h(343),
        direction: if direction == [0.0; 3] {
            [1.0, 0.0, 0.0]
        } else {
            direction
        },
        // The specification: 0x06 is always set.
        value_flag: head.id(90, VALUE_FLAG) | 0x06,
        heights,
        widths,
        cells,
        overrides: table_overrides(head),
    })
}

/// Why a table or a table style is left out of a file of R2000: the
/// format has none before R2004 (written there, a strict reader refuses
/// the file as damaged, mitcad#4877).
pub(super) const BEFORE_R2004: &str = "a file of R2000 has no tables or table styles";

/// Whether a file of `v` has tables and table styles.
pub(super) fn written_in(v: Version) -> bool {
    v >= Version::R2004
}

/// The kinds a file of R2000 has no place for (but multileaders and their
/// styles, [`super::mleader::needs_r2007`]).
pub(super) fn needs_r2004(kind: &str) -> bool {
    matches!(kind, "ACAD_TABLE" | "TABLESTYLE")
}

/// Whether an `ACAD_TABLE`'s groups are a table the writer writes.
pub(super) fn supported(rec: &Rec) -> bool {
    parse(rec.g()).is_some()
}

/// The text's UTF-16 ending in a zero, as a typed value stores a string.
pub(super) fn utf16z(text: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.extend([0, 0]);
    bytes
}

/// A cell's text as a typed value (R2007 on): a general value (512) with
/// its data and the text shown, its flags 6, an empty one's 2, as the
/// cells of the drawings read store theirs.
fn text_value(w: &mut ObjectWriter, text: &str) {
    let bytes = utf16z(text);
    w.data
        .bl(if text.is_empty() { 2 } else { 6 })
        .bl(512)
        .bl(bytes.len() as i32)
        .bytes(&bytes)
        .bl(0);
    tv(w, "");
    tv(w, text);
}

/// A cell's value (R2007): a text cell's text, a field cell's text shown
/// with no data (its field's), nothing for another cell.
fn cell_value(w: &mut ObjectWriter, c: &Cell) {
    match c.kind {
        1 if c.field != 0 => {
            w.data.bl(3).bl(512).bl(0);
            tv(w, "");
            tv(w, &c.text);
        }
        1 => text_value(w, &c.text),
        _ => {
            w.data.bl(1).bl(0).bl(0);
            tv(w, "");
            tv(w, "");
        }
    }
}

/// A cell's overrides of its style; its alignment is a BS, as the one
/// override R2007's sample tables hold (a strict reader refused a raw
/// short, the specification's, in R2004, mitcad#6601).
fn overrides(w: &mut ObjectWriter, o: &Overrides) {
    w.data.bl(o.flags as i32).rc(o.edge as u8);
    if o.flags & 0x01 != 0 {
        w.data.bs(o.alignment as i16);
    }
    if o.flags & 0x02 != 0 {
        w.data.bit(o.filled);
    }
    if o.flags & 0x04 != 0 {
        cmc(w, o.fill.0, o.fill.1);
    }
    if o.flags & 0x08 != 0 {
        cmc(w, o.color.0, o.color.1);
    }
    if o.flags & 0x20 != 0 {
        w.data.bd(o.height);
    }
    for ((color, weight, visible), (cbit, wbit, vbit, _)) in o.borders.iter().zip(CELL_BORDERS) {
        if o.flags & cbit != 0 {
            cmc(w, color.0, color.1);
        }
        if o.flags & wbit != 0 {
            w.data.bs(*weight as i16);
        }
        if o.flags & vbit != 0 {
            w.data.bs(*visible as i16);
        }
    }
}

/// Writes the whole table's overrides (before R2010): a bit for each of
/// its four kinds, then its flags and values.
fn write_table_overrides(w: &mut ObjectWriter, t: &TableOverrides) {
    for block in &t.blocks {
        let Some((flags, items)) = block else {
            w.data.bit(false);
            continue;
        };
        w.data.bit(true).bl(*flags as i32);
        for item in items {
            match item {
                Item::Bit(b) => {
                    w.data.bit(*b);
                }
                Item::Short(x) => {
                    w.data.bs(*x as i16);
                }
                Item::Double(x) => {
                    w.data.bd(*x);
                }
                Item::Color(c) => cmc(w, c.0, c.1),
                // Its handle follows the cells'.
                Item::Style(_) => {}
            }
        }
    }
}

/// The block reference's part of a table: its place, scale, rotation and
/// extrusion, and no attributes.
fn reference(w: &mut ObjectWriter, b: Gs) {
    let [x, y, z] = [b.fd(41, 1.0), b.fd(42, 1.0), b.fd(43, 1.0)];
    w.data.bd3(b.p3(10));
    if [x, y, z] == [1.0; 3] {
        w.data.bb(3);
    } else if x == 1.0 {
        w.data.bb(1).dd(y, 1.0).dd(z, 1.0);
    } else if y == x && z == x {
        w.data.bb(2).rd(x);
    } else {
        w.data.bb(0).rd(x).dd(y, x).dd(z, x);
    }
    w.data.bd(b.deg(50)).bd3(b.extrusion()).bit(false);
}

/// Writes an `ACAD_TABLE`'s own data and handles (its common data
/// written); a table [`supported`] refuses is not written here.
pub(super) fn table(cx: &mut Cx, w: &mut ObjectWriter, rec: &Rec) {
    let all = rec.g();
    let Some(mut t) = parse(all) else {
        return;
    };
    // A cell of a field the drawing does not have shows its own text.
    for c in &mut t.cells {
        if !cx.objects.contains(&c.field) {
            c.field = 0;
        }
    }
    let b = all.sub("AcDbBlockReference");
    let b = if b.0.is_empty() { all } else { b };
    reference(w, b);
    let block = match cx.name("BLOCK_RECORD", &t.block_name) {
        0 => t.block,
        h => h,
    };
    if w.v >= Version::R2010 {
        if t.overrides.any() {
            let why = "a table's overrides of its whole style are not written in R2010 and \
                       later: its style shows them";
            if !cx.warnings.iter().any(|x| x == why) {
                cx.warnings.push(why.to_string());
            }
        }
        content(cx, w, &t, block, b.p3(10));
        return;
    }
    let v = w.v;
    let (rows, columns) = (t.heights.len(), t.widths.len());
    if v == Version::R2007 {
        shared_edges(&mut t.cells, rows, columns);
    }
    w.data
        .bs(t.value_flag as i16)
        .bd3(t.direction)
        .bl(columns as i32)
        .bl(rows as i32);
    for x in &t.widths {
        w.data.bd(*x);
    }
    for x in &t.heights {
        w.data.bd(*x);
    }
    for c in &t.cells {
        w.data
            .bs(c.kind as i16)
            .rc(c.flags as u8)
            .bit(c.merged)
            .bit(c.autofit)
            // A cell of its own spans one column and one row.
            .bl(c.span[0].max(1) as i32)
            .bl(c.span[1].max(1) as i32)
            .bd(c.rotation);
        match c.kind {
            // A field's cell has no text of its own: its field's.
            1 if v < Version::R2007 && c.field == 0 => tv(w, &c.text),
            2 => {
                w.data.bd(c.block_scale).bit(!c.attdefs.is_empty());
                if !c.attdefs.is_empty() {
                    w.data.bs(c.attdefs.len() as i16);
                    for (_, index, value) in &c.attdefs {
                        w.data.bs(*index as i16);
                        tv(w, value);
                    }
                }
            }
            _ => {}
        }
        // A virtual edge alone is an override too: the neighbour's.
        let own = c.overrides.flags != 0 || c.overrides.edge != 0;
        w.data.bit(own);
        if own {
            overrides(w, &c.overrides);
        }
        if v >= Version::R2007 {
            w.data.bl(0);
            cell_value(w, c);
        }
    }
    write_table_overrides(w, &t.overrides);
    w.h(5, block);
    w.h(5, t.style);
    for c in &t.cells {
        if c.kind == 2 {
            w.h(5, c.block);
            for (h, _, _) in &c.attdefs {
                w.h(4, *h);
            }
        } else if c.kind == 1 {
            // Its field's, or none (before R2007 too: the specification
            // has one for each text cell, mitcad#6406).
            w.h(5, c.field);
        }
        if c.overrides.flags & 0x10 != 0 {
            w.h(5, text_style(cx, &c.overrides.text_style));
        }
    }
    // The whole table's text styles.
    if let Some((_, items)) = &t.overrides.blocks[0] {
        for item in items {
            if let Item::Style(name) = item {
                w.h(5, text_style(cx, name));
            }
        }
    }
}

/// The kinds of a cell style's overrides in a table content (the
/// specification's cell style types): a cell's, a row's, a column's and
/// the formatted table data's (the whole table's).
const STYLE_OF_CELL: i32 = 1;
const STYLE_OF_ROW: i32 = 2;
const STYLE_OF_COLUMN: i32 = 3;
const STYLE_OF_TABLE: i32 = 4;

/// A cell style of a column, a row, a cell or the whole table that
/// overrides nothing (R2010 on): its kind and no data.
fn no_cell_style(w: &mut ObjectWriter, kind: i32) {
    w.data.bl(kind).bs(0);
}

/// What the specification gives after a table's content (R2010 on): a
/// short of 38 as the format's own files have it.
const AFTER_CONTENT: i16 = 38;

/// A table's content (R2010 on), then its direction, no break data and
/// its one row range (the table at its place, from its first row to its
/// last: the specification has at least one).
fn content(cx: &Cx, w: &mut ObjectWriter, t: &Table, block: u64, at: [f64; 3]) {
    let (rows, columns) = (t.heights.len(), t.widths.len());
    w.h(5, block);
    w.data.rc(0);
    w.h(4, 0);
    w.data.bl(0);
    if w.v == Version::R2010 {
        // The specification's default.
        w.data.bit(true);
    } else {
        w.data.bl(0);
    }
    tv(w, "");
    tv(w, "");
    w.data.bl(columns as i32);
    for width in &t.widths {
        tv(w, "");
        w.data.bl(0).bl(0);
        no_cell_style(w, STYLE_OF_COLUMN);
        w.data.bl(0).bd(*width);
    }
    w.data.bl(rows as i32);
    for (r, height) in t.heights.iter().enumerate() {
        w.data.bl(columns as i32);
        for c in &t.cells[r * columns..(r + 1) * columns] {
            content_cell(cx, w, c);
        }
        w.data.bl(0).bl(0);
        no_cell_style(w, STYLE_OF_ROW);
        w.data.bl(0).bd(*height);
    }
    // The fields its cells hold, which the table owns.
    let fields: Vec<u64> = t
        .cells
        .iter()
        .filter(|c| c.kind != 2 && c.field != 0)
        .map(|c| c.field)
        .collect();
    w.data.bl(fields.len() as i32);
    for h in fields {
        w.h(3, h);
    }
    // The formatted table data's overrides of the table style: none.
    no_cell_style(w, STYLE_OF_TABLE);
    // The merged ranges: each cell spanning more than itself.
    let mut ranges: Vec<[usize; 4]> = Vec::new();
    for (k, c) in t.cells.iter().enumerate() {
        let (top, left) = (k / columns, k % columns);
        let across = usize::try_from(c.span[0]).unwrap_or(0).max(1);
        let down = usize::try_from(c.span[1]).unwrap_or(0).max(1);
        if c.merged || (across == 1 && down == 1) {
            continue;
        }
        let right = (left + across - 1).min(columns - 1);
        let bottom = (top + down - 1).min(rows - 1);
        if right > left || bottom > top {
            ranges.push([top, left, bottom, right]);
        }
    }
    w.data.bl(ranges.len() as i32);
    for r in ranges {
        for x in r {
            w.data.bl(x as i32);
        }
    }
    w.h(5, t.style);
    w.data.bs(AFTER_CONTENT).bd3(t.direction).bl(0);
    w.data.bl(1).bd3(at).bl(0).bl(rows as i32 - 1);
}

/// A cell of a table content (R2010 on): no tooltip, custom data or
/// linked data; one content (its block with its attribute values, its
/// field, or its text as a string), with a format of its own only for its
/// rotation.
fn content_cell(cx: &Cx, w: &mut ObjectWriter, c: &Cell) {
    w.data.bl(0);
    tv(w, "");
    w.data.bl(0).bl(0).bl(0).bl(1);
    if c.kind == 2 {
        w.data.bl(4);
        w.h(5, c.block);
        w.data.bl(c.attdefs.len() as i32);
        for (h, index, value) in &c.attdefs {
            w.h(4, *h);
            tv(w, value);
            w.data.bl(*index as i32);
        }
    } else {
        if c.field != 0 {
            w.data.bl(2);
            w.h(5, c.field);
        } else {
            w.data.bl(1);
            text_value(w, &c.text);
        }
        w.data.bl(0);
    }
    // Its format: its rotation (0x04) and the overrides it holds of its
    // alignment, color, text style and height.
    let o = &c.overrides;
    let mut flags = 0;
    for (format_bit, bit) in FORMAT_OVERRIDES {
        if o.flags & bit != 0 {
            flags |= format_bit;
        }
    }
    if c.rotation != 0.0 || flags != 0 {
        if c.rotation != 0.0 {
            flags |= 0x04;
        }
        let alignment = if o.flags & 0x01 != 0 { o.alignment } else { 5 };
        let color = if o.flags & 0x08 != 0 {
            o.color
        } else {
            (0, None)
        };
        let style = if o.flags & 0x10 != 0 {
            text_style(cx, &o.text_style)
        } else {
            0
        };
        let height = if o.flags & 0x20 != 0 { o.height } else { 0.0 };
        w.data.bs(1);
        w.data.bl(flags).bl(0).bl(512).bl(0);
        tv(w, "");
        w.data.bd(c.rotation).bd(1.0).bl(alignment as i32);
        cmc(w, color.0, color.1);
        w.h(5, style);
        w.data.bd(height);
    } else {
        w.data.bs(0);
    }
    // Its own overrides of its style (its fill and borders), its style
    // (the row's) and no geometry.
    own_cell_style(w, o);
    w.data.bl(0).bl(0);
}

/// A cell's own overrides of its style (R2010 on): its fill and each of
/// its borders' color, line weight and visibility; no data when it
/// overrides none of them.
fn own_cell_style(w: &mut ObjectWriter, o: &Overrides) {
    let filled = o.flags & FILL_OVERRIDES != 0;
    // Each border it overrides: its edge, what of it, its values.
    let mut borders = Vec::new();
    for (edge, (border, (color, weight, visible, _))) in [1, 2, 4, 8]
        .into_iter()
        .zip(o.borders.iter().zip(CELL_BORDERS))
    {
        let mut what = 0;
        for (cell_bit, bit) in [
            (color, BORDER_COLOR),
            (weight, BORDER_WEIGHT),
            (visible, BORDER_INVISIBLE),
        ] {
            if o.flags & cell_bit != 0 {
                what |= bit;
            }
        }
        if what != 0 {
            borders.push((edge, what, border));
        }
    }
    if !filled && borders.is_empty() {
        no_cell_style(w, STYLE_OF_CELL);
        return;
    }
    w.data.bl(STYLE_OF_CELL).bs(1);
    w.data.bl(if filled { BACKGROUND } else { 0 }).bl(0);
    // A fill's color alone, without its being shown, is a fill shown.
    let shown = filled && (o.filled || o.flags & 0x02 == 0);
    background(w, o.fill, shown);
    w.data.bl(1);
    // Its content's format overrides nothing here: the content has its own.
    w.data.bl(0).bl(0).bl(512).bl(0);
    tv(w, "");
    w.data.bd(0.0).bd(1.0).bl(5);
    cmc(w, 0, None);
    w.h(5, 0);
    w.data.bd(0.0);
    // No margins.
    w.data.bs(0).bl(borders.len() as i32);
    for (edge, what, (color, weight, visible)) in borders {
        w.data.bl(edge).bl(what).bl(1);
        cmc(w, color.0, color.1);
        w.data.bl(*weight as i32);
        w.h(5, 0);
        w.data.bl(i32::from(*visible == 0)).bd(DOUBLE_SPACING);
    }
}

/// The spacing of a double border's lines, as the table styles of the
/// drawings read have it.
const DOUBLE_SPACING: f64 = 0.045;

// --- Table styles --------------------------------------------------------------------

/// A border of a row: its line weight, whether it is shown, its color.
#[derive(Clone, Copy, Debug)]
struct Border {
    weight: i64,
    visible: bool,
    color: Color,
}

/// A row of a table style as its groups give it.
#[derive(Clone, Debug)]
struct Row {
    text_style: String,
    height: f64,
    alignment: i64,
    color: Color,
    fill: Color,
    filled: bool,
    /// In DXF's order: top, inside horizontal, bottom, left, inside
    /// vertical, right.
    borders: [Border; 6],
    data_type: Option<i64>,
    unit: i64,
    format: String,
}

/// The groups holding a row's group: the row's, else those before the
/// rows when they have it.
fn pick<'a>(groups: Gs<'a>, head: Gs<'a>, code: i32) -> Gs<'a> {
    if !groups.has(code) && head.has(code) {
        head
    } else {
        groups
    }
}

/// A row from its groups (from its 7 on), the groups before the rows
/// standing in for those it lacks.
fn row(groups: Gs, head: Gs) -> Row {
    let at = |code: i32| pick(groups, head, code);
    let mut borders = [Border {
        weight: -2,
        visible: true,
        color: (0, None),
    }; 6];
    for (k, b) in (0i32..).zip(borders.iter_mut()) {
        b.weight = at(274 + k).id(274 + k, -2);
        b.visible = at(284 + k).id(284 + k, 1) != 0;
        b.color = color_of(at(64 + k), 64 + k, 0);
    }
    Row {
        text_style: groups.text(7),
        height: at(140).fd(140, 0.0),
        alignment: at(170).id(170, 1),
        color: color_of(at(62), 62, 0),
        fill: color_of(at(63), 63, 7),
        filled: at(283).id(283, 0) != 0,
        borders,
        data_type: at(90).i(90),
        unit: at(91).id(91, 0),
        format: at(1).text(1),
    }
}

/// A text style's handle by name, else `Standard`'s.
fn text_style(cx: &Cx, name: &str) -> u64 {
    match cx.name("STYLE", name) {
        0 => cx.name("STYLE", "Standard"),
        h => h,
    }
}

/// Writes a `TABLESTYLE`'s own data and handles.
pub(super) fn style(cx: &Cx, w: &mut ObjectWriter, all: Gs) {
    let g = all.sub("AcDbTableStyle");
    let g = if g.0.is_empty() { all } else { g };
    let first = g.0.iter().position(|x| x.0 == 7).unwrap_or(g.0.len());
    let head = Gs(&g.0[..first]);
    let mut rows: Vec<Row> = Vec::new();
    let mut k = first;
    while k < g.0.len() && rows.len() < 3 {
        let end = g.0[k + 1..]
            .iter()
            .position(|x| x.0 == 7)
            .map_or(g.0.len(), |p| k + 1 + p);
        rows.push(row(Gs(&g.0[k..end]), head));
        k = end;
    }
    while rows.len() < 3 {
        let mut r = row(Gs(&[]), head);
        r.text_style = "Standard".to_string();
        rows.push(r);
    }
    // The title's left-out flag: the last 280 before the rows (a file's
    // first may be its version).
    let no_title = head
        .all(280)
        .last()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0);
    if w.v >= Version::R2010 {
        cell_styles(cx, w, head, &rows);
        return;
    }
    let v = w.v;
    tv(w, &head.text(3));
    w.data
        .bs(head.id(70, 0) as i16)
        .bs(head.id(71, 0) as i16)
        .bd(head.fd(40, 0.0))
        .bd(head.fd(41, 0.0))
        .bit(no_title != 0)
        .bit(head.id(281, 0) != 0);
    for r in &rows {
        w.h(5, text_style(cx, &r.text_style));
        w.data.bd(r.height).bs(r.alignment as i16);
        cmc(w, r.color.0, r.color.1);
        cmc(w, r.fill.0, r.fill.1);
        w.data.bit(r.filled);
        for b in &r.borders {
            w.data.bs(b.weight as i16).bit(b.visible);
            cmc(w, b.color.0, b.color.1);
        }
        if v >= Version::R2007 {
            w.data.bl(r.data_type.unwrap_or(0) as i32).bl(r.unit as i32);
            tv(w, &r.format);
        }
    }
}

/// The edges of a cell style's borders (1 top, 2 right, 4 bottom, 8 left,
/// 16 inside vertical, 32 inside horizontal) and the place of each in
/// DXF's six.
const EDGES: [(i32, usize); 6] = [(1, 0), (2, 5), (4, 2), (8, 3), (16, 4), (32, 1)];

/// A background color (R2010 on): the color as [`cmc`] writes it, none
/// with the method 0xC8.
fn background(w: &mut ObjectWriter, fill: Color, filled: bool) {
    if filled {
        cmc(w, fill.0, fill.1);
    } else {
        w.data.bs(0).bl(0xC800_0000_u32 as i32).rc(0);
    }
}

/// The merge flag of the title's cell style: its row is one cell.
const MERGE_ALL: i32 = 0x8000;

/// A cell style of a table style (R2010 on), as those of the drawings
/// read are laid out: its merge flags, its background, its content's
/// format (text style, height, alignment, color, data type, unit and
/// format), its margins and, when `borders`, its six borders.
fn cell_style(
    cx: &Cx,
    w: &mut ObjectWriter,
    r: &Row,
    merge: i32,
    margins: [f64; 6],
    borders: bool,
) {
    w.data.bl(5).bs(1).bl(0).bl(merge);
    background(w, r.fill, r.filled);
    w.data.bl(1);
    w.data
        .bl(0)
        .bl(0)
        .bl(r.data_type.unwrap_or(512) as i32)
        .bl(r.unit as i32);
    tv(w, &r.format);
    w.data.bd(0.0).bd(1.0).bl(r.alignment as i32);
    cmc(w, r.color.0, r.color.1);
    let style = if r.text_style.is_empty() {
        0
    } else {
        text_style(cx, &r.text_style)
    };
    w.h(5, style);
    w.data.bd(r.height);
    w.data.bs(1);
    for x in margins {
        w.data.bd(x);
    }
    if !borders {
        w.data.bl(0);
        return;
    }
    w.data.bl(EDGES.len() as i32);
    for (edge, k) in EDGES {
        let b = r.borders[k];
        w.data.bl(edge).bl(0).bl(1);
        cmc(w, b.color.0, b.color.1);
        w.data.bl(b.weight as i32);
        w.h(5, 0);
        w.data.bl(i32::from(!b.visible)).bd(DOUBLE_SPACING);
    }
}

/// A table style of R2010 or later: its description and flags, no
/// template, the table's own cell style (its text as the data's high, top
/// left) with the flow of its rows, then the title's, the header's and the
/// data's cell styles (DXF's rows 2, 3 and 1), each with the style's
/// margins: vertical, horizontal, bottom, right, and the spacings between
/// a cell's contents, three times the margins as in the drawings read.
fn cell_styles(cx: &Cx, w: &mut ObjectWriter, head: Gs, rows: &[Row]) {
    w.data.rc(0);
    tv(w, &head.text(3));
    w.data.bl(head.id(71, 0) as i32).bl(101);
    w.h(5, 0);
    let (horizontal, vertical) = (head.fd(40, 0.0), head.fd(41, 0.0));
    let own = Row {
        text_style: String::new(),
        height: rows[0].height,
        alignment: 1,
        color: (0, None),
        fill: (0, None),
        filled: false,
        borders: rows[0].borders,
        data_type: Some(512),
        unit: 0,
        format: String::new(),
    };
    let margins = [
        vertical,
        horizontal,
        vertical,
        horizontal,
        3.0 * horizontal,
        3.0 * vertical,
    ];
    let flow = if head.id(70, 0) != 0 { BOTTOM_UP } else { 0 };
    cell_style(cx, w, &own, flow, margins, false);
    w.data.bl(4).bl(2);
    tv(w, "Table");
    w.data.bl(3);
    for (id, name, k) in [(1, "_TITLE", 1), (2, "_HEADER", 2), (3, "_DATA", 0)] {
        w.data.bl(id);
        let merge = if id == 1 { MERGE_ALL } else { 0 };
        cell_style(cx, w, &rows[k], merge, margins, true);
        w.data.bl(id).bl(if id == 3 { 2 } else { 1 });
        tv(w, name);
    }
}
