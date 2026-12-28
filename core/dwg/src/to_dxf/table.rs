// SPDX-License-Identifier: MIT
//! Tables (`ACAD_TABLE`, a class entity) and table styles (`TABLESTYLE`,
//! a class object) as DXF's groups (mitcad#4752).
//!
//! A table is read in three layouts. Up to R2004 each cell holds its text
//! or block, as the specification gives it: a text cell has a handle, its
//! field object's, and a text only where that is NULL (mitcad#6406). In
//! R2007 a cell's text is a
//! typed value (its type, its data and the text shown) after the cell's
//! overrides of its style, and each text cell has one handle, its field
//! object's (none for a plain text): so R2007's tables of the sample
//! drawings are laid out, all of them read to their data's end. A field
//! cell stores no text: it gets its field's ([`field::fill_cells`]). From
//! R2010 the rows, columns and cells are a table content (columns with
//! their widths, rows with their heights and cells, each cell's contents
//! a value, a field or a block, the merged ranges, the table's style),
//! read as the specification gives it: no sample drawing of R2010 or
//! later holds a table, so that layout is not yet checked against one.
//!
//! A table style is read in two layouts: up to R2007 its three rows'
//! styles as the specification gives them; from R2010 cell styles (the
//! table's own, then the title's, the header's and the data's, each its
//! background, content format, margins and borders), as every table
//! style of the sample drawings of R2010 and R2018 is laid out. Both
//! become the DXF form of three rows (data, title, header).
//!
//! A cell's overrides of its style are read in R2007's layout in every
//! version before R2010 (up to R2004 after its text or block, as the
//! specification orders them; mitcad#4877, the DWG writer writes them
//! so): alignment, fill, colors, text style, text height and each
//! border's color, line weight and visibility, the text style's handle
//! after the cell's own handles. The whole table's overrides of its style
//! and its borders' colors, line weights and visibility follow the cells
//! as the specification gives them ([`table_overrides`]), their text
//! styles' handles after the cells'. From R2010 a cell's content format
//! overrides its alignment, color, text style and height, read as a cell's
//! overrides of those before R2010.
//!
//! What is refused, and so kept as stored with its reason (the import's
//! warnings say it): a table with attributes of its own; a typed value of
//! an object or of a type not known ([`field::value`]); from R2010 a cell
//! content of a type not known. A kept table is drawn by its proxy
//! graphics where the file has them. Anything whose data has fields left
//! past the layout read is refused too ([`Obj::at_data_end`]).

use crate::{DwgError, Version};

use super::entities::count;
use super::field;
use super::frame::{Obj, cmc, color_groups, color_of_value};
use super::{G, Item, V};

/// The block reference's part of a table: its place, scale, rotation and
/// extrusion.
struct Head {
    at: [f64; 3],
    scale: [f64; 3],
    rotation: f64,
    extrusion: [f64; 3],
}

fn head(o: &mut Obj) -> Result<Head, DwgError> {
    let v = o.v;
    let d = &mut o.data;
    let at = d.bd3()?;
    let scale = if v < Version::R2000 {
        d.bd3()?
    } else {
        match d.bb()? {
            3 => [1.0; 3],
            1 => [1.0, d.dd(1.0)?, d.dd(1.0)?],
            2 => {
                let x = d.rd()?;
                [x; 3]
            }
            _ => {
                let x = d.rd()?;
                [x, d.dd(x)?, d.dd(x)?]
            }
        }
    };
    let rotation = d.bd()?;
    let extrusion = d.bd3()?;
    if d.bit()? {
        return Err(DwgError::Unsupported(
            "a table with attributes of its own".to_string(),
        ));
    }
    Ok(Head {
        at,
        scale,
        rotation,
        extrusion,
    })
}

/// A cell as read: its groups, its text, and the handles that follow.
#[derive(Default)]
struct Cell {
    g: G,
    /// A text cell's text.
    text: Option<String>,
    /// A block cell: its block and its attribute definitions' handles.
    block: Option<u64>,
    attdefs: Vec<u64>,
    /// The field object of a text cell (0 for none).
    field: u64,
}

impl Cell {
    /// The cell's groups: its own, its text in pieces of 250 characters
    /// (2, the last one 1; DXF's lines are short), its field, its block
    /// and attribute definitions.
    fn groups(self) -> G {
        let mut g = self.g;
        if let Some(text) = self.text {
            let chars: Vec<char> = text.chars().collect();
            let pieces: Vec<String> = chars.chunks(250).map(|c| c.iter().collect()).collect();
            let last = pieces.len().saturating_sub(1);
            for (k, piece) in pieces.iter().enumerate() {
                if k < last {
                    g.s(2, piece.clone());
                }
            }
            g.s(1, pieces.last().cloned().unwrap_or_default());
        }
        if self.field != 0 {
            g.h(344, self.field);
        }
        if let Some(block) = self.block {
            g.h(340, block);
        }
        for h in self.attdefs {
            g.h(331, h);
        }
        g
    }
}

/// An `ACAD_TABLE`: its block reference's part (its `*T` block, place,
/// scale, rotation), its direction, rows and columns, and its cells'
/// texts and blocks.
pub(super) fn table(o: &mut Obj, item: &mut Item) -> Result<(), DwgError> {
    let head = head(o)?;
    if o.v >= Version::R2010 {
        return content_table(o, item, head);
    }
    let v = o.v;
    let d = &mut o.data;
    let value_flag = d.bs()?;
    let direction = d.bd3()?;
    let columns = d.bl()?;
    let rows = d.bl()?;
    let columns = count(o, columns, 2)?;
    let rows = count(o, rows, 2)?;
    let cells_n = rows
        .checked_mul(columns)
        .filter(|n| *n > 0)
        .ok_or_else(|| {
            DwgError::Corrupt(format!("a table of {rows} rows and {columns} columns"))
        })?;
    let cells_n = count(o, i32::try_from(cells_n).unwrap_or(i32::MAX), 18)?;
    let mut widths = Vec::with_capacity(columns.min(1024));
    for _ in 0..columns {
        widths.push(o.data.bd()?);
    }
    let mut heights = Vec::with_capacity(rows.min(1024));
    for _ in 0..rows {
        heights.push(o.data.bd()?);
    }
    // The handles: its block, its style, then each cell's own in the cells'
    // order (a text cell's field object, a block cell's block and attribute
    // definitions, its overrides' text style): each taken with its cell, as
    // a text cell before R2007 has its text only without a field
    // (mitcad#6406).
    let block = o.h()?;
    let style = o.h()?;
    let mut cells: Vec<Cell> = Vec::with_capacity(cells_n.min(4096));
    for _ in 0..cells_n {
        let d = &mut o.data;
        let kind = d.bs()?;
        let flags = d.rc()?;
        let merged = d.bit()?;
        let autofit = d.bit()?;
        let width = d.bl()?;
        let height = d.bl()?;
        let cell_rotation = d.bd()?;
        let mut cell = Cell::default();
        let g = &mut cell.g;
        g.i(171, i64::from(kind));
        g.i(172, i64::from(flags));
        g.i(173, i64::from(merged));
        g.i(174, i64::from(autofit));
        g.i(175, i64::from(width));
        g.i(176, i64::from(height));
        g.r(145, cell_rotation);
        match kind {
            1 => {
                cell.field = o.h()?;
                // From R2007 the text is the cell's value, after its
                // overrides; before, a field's cell shows its field's.
                cell.text = Some(if v < Version::R2007 && cell.field == 0 {
                    o.text()?
                } else {
                    String::new()
                });
            }
            2 => {
                cell.block = Some(o.h()?);
                let block_scale = o.data.bd()?;
                cell.g.r(144, block_scale);
                if o.data.bit()? {
                    let n = o.data.bs()?;
                    let n = count(o, i32::from(n), 2)?;
                    cell.g.i(179, n as i64);
                    for _ in 0..n {
                        let index = o.data.bs()?;
                        let text = o.text()?;
                        cell.g.i(179, i64::from(index));
                        cell.g.s(300, text);
                    }
                    for _ in 0..n {
                        let h = o.h()?;
                        cell.attdefs.push(h);
                    }
                }
            }
            _ => {}
        }
        if o.data.bit()? {
            // Up to R2004 in the same layout as R2007's (mitcad#4877).
            let flags = cell_overrides(o, &mut cell.g)?;
            if flags & 0x10 != 0 {
                let h = o.h()?;
                cell.g.n(7, h);
            }
        }
        if v >= Version::R2007 {
            let _unknown = o.data.bl()?;
            let shown = value(o)?;
            if kind == 1 {
                cell.text = Some(shown);
            }
        }
        cells.push(cell);
    }
    let overrides = table_overrides(o)?;
    o.at_data_end()?;
    // The whole table's text styles.
    let mut overrides_groups = overrides.before;
    for _ in 0..overrides.styles {
        let h = o.h()?;
        overrides_groups.n(7, h);
    }
    overrides_groups.extend(overrides.after);
    let shape = Shape {
        block,
        style,
        direction,
        value_flag: i64::from(value_flag),
        heights,
        widths,
        overrides: overrides_groups,
    };
    write(item, &head, shape, cells);
    Ok(())
}

/// The flag of a table's values (DXF 90) as the drawings read have it and
/// a table made in MitCad has it; R2010's layout has no field for it.
pub(crate) const VALUE_FLAG: i64 = 22;

/// The table's own part of its DXF form.
struct Shape {
    block: u64,
    style: u64,
    direction: [f64; 3],
    value_flag: i64,
    heights: Vec<f64>,
    widths: Vec<f64>,
    /// The whole table's overrides: 93 and the groups after it.
    overrides: G,
}

fn write(item: &mut Item, head: &Head, shape: Shape, cells: Vec<Cell>) {
    item.kind = "ACAD_TABLE".to_string();
    let g = &mut item.body;
    g.s(100, "AcDbBlockReference");
    g.n(2, shape.block);
    g.p3(10, head.at);
    if head.scale != [1.0; 3] {
        g.r(41, head.scale[0]);
        g.r(42, head.scale[1]);
        g.r(43, head.scale[2]);
    }
    if head.rotation != 0.0 {
        g.deg(50, head.rotation);
    }
    g.extrusion(head.extrusion);
    g.s(100, "AcDbTable");
    g.i(280, 0);
    g.h(342, shape.style);
    g.h(343, shape.block);
    g.p3(11, shape.direction);
    g.i(90, shape.value_flag);
    g.i(91, shape.heights.len() as i64);
    g.i(92, shape.widths.len() as i64);
    g.extend(shape.overrides);
    for h in shape.heights {
        g.r(141, h);
    }
    for w in shape.widths {
        g.r(142, w);
    }
    for cell in cells {
        g.extend(cell.groups());
    }
}

/// A cell's overrides of its style (before R2010): their flags, the
/// virtual edge, then each value set, in the flags' order as R2007's
/// drawings store them (the alignment a BS), as their DXF groups: the
/// alignment 170, fill 283, fill color 63, text color 64, text height
/// 140, and each border's color, line weight and visibility (top 69, 279,
/// 289; right 65, 275, 285; bottom 66, 276, 286; left 68, 278, 288). The
/// text style's (0x10) handle follows the cell's own handles. Returns the
/// flags.
fn cell_overrides(o: &mut Obj, g: &mut G) -> Result<i32, DwgError> {
    let flags = o.data.bl()?;
    let edge = o.data.rc()?;
    g.i(91, i64::from(flags));
    g.i(178, i64::from(edge));
    if flags & 0x01 != 0 {
        let alignment = o.data.bs()?;
        g.i(170, i64::from(alignment));
    }
    if flags & 0x02 != 0 {
        let filled = o.data.bit()?;
        g.i(283, i64::from(filled));
    }
    if flags & 0x04 != 0 {
        let fill = cmc(o)?;
        color_groups(g, 63, fill);
    }
    if flags & 0x08 != 0 {
        let color = cmc(o)?;
        color_groups(g, 64, color);
    }
    if flags & 0x20 != 0 {
        let height = o.data.bd()?;
        g.r(140, height);
    }
    // Each border's color, line weight and visibility: top, right,
    // bottom, left.
    for (color, weight, visible, [c, w, s]) in CELL_BORDERS {
        if flags & color != 0 {
            let x = cmc(o)?;
            color_groups(g, c, x);
        }
        if flags & weight != 0 {
            let x = o.data.bs()?;
            g.i(w, i64::from(x));
        }
        if flags & visible != 0 {
            let x = o.data.bs()?;
            g.i(s, i64::from(x));
        }
    }
    Ok(flags)
}

/// A cell's borders' overrides: the flags' bits of each border's color,
/// line weight and visibility, and their DXF codes; top, right, bottom,
/// left.
const CELL_BORDERS: [(i32, i32, i32, [i32; 3]); 4] = [
    (0x40, 0x400, 0x4000, [69, 279, 289]),
    (0x80, 0x800, 0x8000, [65, 275, 285]),
    (0x100, 0x1000, 0x10000, [66, 276, 286]),
    (0x200, 0x2000, 0x20000, [68, 278, 288]),
];

/// How an override's value is stored.
#[derive(Clone, Copy)]
enum Kind {
    Bit,
    Short,
    Double,
    Color,
    /// A text style: its handle follows the cells' handles.
    Style,
}

/// The whole table's overrides of its style (before R2010), in the
/// flags' order as the specification gives them: each flag's bit, how its
/// value is stored and its DXF code. The header's left-out flag (281,
/// [`HEADER_LEFT_OUT`]) has no value: the flag alone says it.
const TABLE_OVERRIDES: [(i32, Kind, i32); 22] = [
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

/// The flag of the whole table's overrides that leaves its header out
/// (281): the specification gives it no data, it is true where it is set.
/// A bit read or written for it moves everything after it (mitcad#6601).
pub(crate) const HEADER_LEFT_OUT: i32 = 0x2;

/// The whole table's overrides as read: the groups before their text
/// styles, how many text styles' handles follow the cells', the groups
/// after them.
struct TableOverrides {
    before: G,
    styles: usize,
    after: G,
}

/// No overrides of the whole table: 93 0.
fn no_overrides() -> G {
    let mut g = G::default();
    g.i(93, 0);
    g
}

/// The whole table's overrides (before R2010): of its style (a bit, then
/// its flags, 93, and their values, [`TABLE_OVERRIDES`]); of its borders'
/// colors (a bit, its flags, 94, a color each), line weights (95, a BS
/// each) and visibility (96, a BS each), each flag of the 18 a row's
/// border (codes 64, 65, 66, 63, 68, 69; 274 to 279; 284 to 289).
fn table_overrides(o: &mut Obj) -> Result<TableOverrides, DwgError> {
    let mut out = TableOverrides {
        before: no_overrides(),
        styles: 0,
        after: G::default(),
    };
    if o.data.bit()? {
        let flags = o.data.bl()?;
        out.before = G::default();
        out.before.i(93, i64::from(flags));
        for (k, (bit, kind, code)) in TABLE_OVERRIDES.into_iter().enumerate() {
            if flags & bit != 0 {
                let g = if out.styles > 0 {
                    &mut out.after
                } else {
                    &mut out.before
                };
                match kind {
                    Kind::Bit => {
                        let x = o.data.bit()?;
                        g.i(code, i64::from(x));
                    }
                    Kind::Short => {
                        let x = o.data.bs()?;
                        g.i(code, i64::from(x));
                    }
                    Kind::Double => {
                        let x = o.data.bd()?;
                        g.r(code, x);
                    }
                    Kind::Color => {
                        let x = cmc(o)?;
                        color_groups(g, code, x);
                    }
                    Kind::Style => out.styles += 1,
                }
            }
            // After the title's, as the flags are ordered.
            if k == 0 && flags & HEADER_LEFT_OUT != 0 {
                out.before.i(281, 1);
            }
        }
    }
    let colors = [64, 65, 66, 63, 68, 69];
    for (marker, first) in [(94, 0), (95, 274), (96, 284)] {
        if !o.data.bit()? {
            continue;
        }
        let flags = o.data.bl()?;
        let g = &mut out.after;
        g.i(marker, i64::from(flags));
        for k in 0..18 {
            if flags & (1 << k) == 0 {
                continue;
            }
            if marker == 94 {
                let x = cmc(o)?;
                color_groups(g, colors[k % 6], x);
            } else {
                let x = o.data.bs()?;
                g.i(first + (k % 6) as i32, i64::from(x));
            }
        }
    }
    Ok(out)
}

/// A typed value's text (R2007 on, [`field::value`]): the text shown,
/// or the data's text where none is shown. A value of an object is
/// refused (where its handle stands among a table's is not known).
fn value(o: &mut Obj) -> Result<String, DwgError> {
    Ok(field::value(o, false)?.text())
}

/// A color with its method: the index and RGB value as [`cmc`] gives
/// them, and whether it is a color at all (a background of none is
/// stored with the method 0xC8).
fn color_with_method(o: &mut Obj) -> Result<((i16, Option<u32>), bool), DwgError> {
    let index = o.data.bs()?;
    let rgb = o.data.bl()? as u32;
    let flags = o.data.rc()?;
    if flags & 1 != 0 {
        o.text()?;
    }
    if flags & 2 != 0 {
        o.text()?;
    }
    let some = rgb >> 24 != 0xc8;
    Ok((color_of_value(index, rgb), some))
}

/// A content format (R2010 on): how a cell's content is shown.
struct Format {
    /// The properties it overrides ([`FORMAT_OVERRIDES`]).
    overrides: i32,
    data_type: i32,
    unit_type: i32,
    format: String,
    rotation: f64,
    alignment: i32,
    color: (i16, Option<u32>),
    text_style: u64,
    height: f64,
}

fn content_format(o: &mut Obj) -> Result<Format, DwgError> {
    let d = &mut o.data;
    let overrides = d.bl()?;
    let _properties = d.bl()?;
    let data_type = d.bl()?;
    let unit_type = d.bl()?;
    let format = o.text()?;
    let d = &mut o.data;
    let rotation = d.bd()?;
    let _block_scale = d.bd()?;
    let alignment = d.bl()?;
    let color = cmc(o)?;
    let text_style = o.h()?;
    let height = o.data.bd()?;
    Ok(Format {
        overrides,
        data_type,
        unit_type,
        format,
        rotation,
        alignment,
        color,
        text_style,
        height,
    })
}

/// The flags of a cell style's overrides of its background and its text
/// flow from bottom to top (merge flags), and of a border's: its line
/// weight, color and invisibility.
pub(crate) const BACKGROUND: i32 = 0x200;
pub(crate) const BOTTOM_UP: i32 = 0x1_0000;
pub(crate) const BORDER_WEIGHT: i32 = 0x2;
pub(crate) const BORDER_COLOR: i32 = 0x8;
pub(crate) const BORDER_INVISIBLE: i32 = 0x10;

/// A border of a cell style (R2010 on).
struct Border {
    /// What of the border it overrides.
    overrides: i32,
    weight: i32,
    color: (i16, Option<u32>),
    visible: bool,
}

/// A cell style (R2010 on): its background, content format, margins
/// (vertical, horizontal, bottom, right and the two spacings) and borders
/// by edge (1 top, 2 right, 4 bottom, 8 left, 16 inside vertical, 32
/// inside horizontal). A style with no data has none of them.
#[derive(Default)]
struct CellStyle {
    /// What a cell's own style overrides ([`BACKGROUND`] is read).
    overrides: i32,
    /// Its merge flags ([`BOTTOM_UP`] is read).
    merge: i32,
    background: Option<((i16, Option<u32>), bool)>,
    format: Option<Format>,
    margins: Option<[f64; 6]>,
    borders: Vec<(i32, Border)>,
}

fn cell_style(o: &mut Obj) -> Result<CellStyle, DwgError> {
    let _kind = o.data.bl()?;
    let data = o.data.bs()?;
    let mut style = CellStyle::default();
    if data == 0 {
        return Ok(style);
    }
    style.overrides = o.data.bl()?;
    style.merge = o.data.bl()?;
    style.background = Some(color_with_method(o)?);
    let _layout = o.data.bl()?;
    style.format = Some(content_format(o)?);
    if o.data.bs()? & 1 != 0 {
        let mut margins = [0.0; 6];
        for m in &mut margins {
            *m = o.data.bd()?;
        }
        style.margins = Some(margins);
    }
    let n = o.data.bl()?;
    let n = count(o, n, 2)?;
    for _ in 0..n {
        let edge = o.data.bl()?;
        if edge == 0 {
            // No edge: no fields.
            continue;
        }
        let overrides = o.data.bl()?;
        let _kind = o.data.bl()?;
        let color = cmc(o)?;
        let weight = o.data.bl()?;
        let _linetype = o.h()?;
        let invisible = o.data.bl()?;
        let _double = o.data.bd()?;
        style.borders.push((
            edge,
            Border {
                overrides,
                weight,
                color,
                visible: invisible == 0,
            },
        ));
    }
    Ok(style)
}

/// A custom data collection (R2010 on): its value, then its items, each
/// a name and a typed value.
fn custom_data(o: &mut Obj) -> Result<(), DwgError> {
    let _data = o.data.bl()?;
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    for _ in 0..n {
        o.text()?;
        value(o)?;
    }
    Ok(())
}

/// An `ACAD_TABLE` of R2010 or later: its table content (columns, rows
/// and cells, merged ranges, style), then its direction and breaks. The
/// handles are taken in the data's order after the block's (not yet
/// checked against a drawing: see the module's documentation).
fn content_table(o: &mut Obj, item: &mut Item, head: Head) -> Result<(), DwgError> {
    let v = o.v;
    let block = o.h()?;
    let _flag = o.data.rc()?;
    let _unknown = o.h()?;
    let _unknown = o.data.bl()?;
    if v == Version::R2010 {
        o.data.bit()?;
    } else {
        o.data.bl()?;
    }
    let _name = o.text()?;
    let _description = o.text()?;
    let columns = o.data.bl()?;
    let columns = count(o, columns, 8)?;
    let mut widths = Vec::with_capacity(columns.min(1024));
    for _ in 0..columns {
        let _name = o.text()?;
        custom_data(o)?;
        cell_style(o)?;
        let _style = o.data.bl()?;
        widths.push(o.data.bd()?);
    }
    let rows = o.data.bl()?;
    let rows = count(o, rows, 8)?;
    if rows == 0 || columns == 0 {
        return Err(DwgError::Corrupt(format!(
            "a table of {rows} rows and {columns} columns"
        )));
    }
    let mut heights = Vec::with_capacity(rows.min(1024));
    let mut cells: Vec<Cell> = Vec::new();
    for _ in 0..rows {
        let n = o.data.bl()?;
        let n = count(o, n, 8)?;
        if n != columns {
            return Err(DwgError::Corrupt(format!(
                "a table row of {n} cells in {columns} columns"
            )));
        }
        for _ in 0..n {
            cells.push(content_cell(o)?);
        }
        custom_data(o)?;
        cell_style(o)?;
        let _style = o.data.bl()?;
        heights.push(o.data.bd()?);
    }
    let fields = o.data.bl()?;
    let fields = count(o, fields, 2)?;
    for _ in 0..fields {
        o.h()?;
    }
    // The formatted table data's overrides of the table style (the
    // specification's, before the merged ranges; mitcad#4877).
    cell_style(o)?;
    // The merged ranges: the first cell spans them, the others are merged
    // into it.
    let ranges = o.data.bl()?;
    let ranges = count(o, ranges, 8)?;
    let mut spans: Vec<([usize; 2], [usize; 2])> = Vec::with_capacity(ranges.min(1024));
    for _ in 0..ranges {
        let mut r = [0usize; 4];
        for x in &mut r {
            *x = usize::try_from(o.data.bl()?)
                .map_err(|_| DwgError::Corrupt("a merged range before the table".to_string()))?;
        }
        let [top, left, bottom, right] = r;
        if bottom < top || right < left || bottom >= rows || right >= columns {
            return Err(DwgError::Corrupt(format!(
                "a merged range of rows {top} to {bottom} and columns {left} to {right}"
            )));
        }
        spans.push(([top, left], [bottom, right]));
    }
    let style = o.h()?;
    let _unknown = o.data.bs()?;
    let direction = o.data.bd3()?;
    if o.data.bl()? != 0 {
        let d = &mut o.data;
        let _flag = d.bl()?;
        let _flow = d.bl()?;
        let _spacing = d.bd()?;
        let _unknown = d.bl()?;
        let _unknown = d.bl()?;
        let n = d.bl()?;
        let n = count(o, n, 8)?;
        for _ in 0..n {
            o.data.bd3()?;
            o.data.bd()?;
            o.data.bl()?;
        }
    }
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    for _ in 0..n {
        o.data.bd3()?;
        o.data.bl()?;
        o.data.bl()?;
    }
    o.at_data_end()?;
    for ([top, left], [bottom, right]) in spans {
        for row in top..=bottom {
            for column in left..=right {
                let first = row == top && column == left;
                let cell = &mut cells[row * columns + column];
                let g = &mut cell.g;
                for (code, group) in &mut g.0 {
                    match (*code, first) {
                        (173, false) => *group = V::I(1),
                        (175, true) => *group = V::I((right - left + 1) as i64),
                        (176, true) => *group = V::I((bottom - top + 1) as i64),
                        _ => {}
                    }
                }
            }
        }
    }
    let shape = Shape {
        block,
        style,
        direction,
        value_flag: VALUE_FLAG,
        heights,
        widths,
        overrides: no_overrides(),
    };
    write(item, &head, shape, cells);
    Ok(())
}

/// A cell of a table content (R2010 on): its flags, tooltip, custom
/// data, linked data, contents (a value, a field or a block with its
/// attributes, each with its format's overrides), style and geometry.
fn content_cell(o: &mut Obj) -> Result<Cell, DwgError> {
    let _flags = o.data.bl()?;
    let _tooltip = o.text()?;
    custom_data(o)?;
    if o.data.bl()? != 0 {
        o.h()?;
        o.data.bl()?;
        o.data.bl()?;
        o.data.bl()?;
    }
    let mut cell = Cell::default();
    let mut rotation = 0.0;
    let mut format: Option<Format> = None;
    let mut text: Option<String> = None;
    let mut attdefs: Vec<(u64, i32, String)> = Vec::new();
    let n = o.data.bl()?;
    let n = count(o, n, 4)?;
    for _ in 0..n {
        match o.data.bl()? {
            1 => text = Some(value(o)?),
            2 => {
                cell.field = o.h()?;
                text.get_or_insert_with(String::new);
            }
            4 => cell.block = Some(o.h()?),
            kind => {
                return Err(DwgError::Unsupported(format!(
                    "a table cell's content of the type {kind}"
                )));
            }
        }
        let attributes = o.data.bl()?;
        let attributes = count(o, attributes, 4)?;
        for _ in 0..attributes {
            let attdef = o.h()?;
            let value = o.text()?;
            let index = o.data.bl()?;
            attdefs.push((attdef, index, value));
        }
        if o.data.bs()? != 0 {
            let f = content_format(o)?;
            rotation = f.rotation;
            format = Some(f);
        }
    }
    // The cell's own overrides of its style (the specification's, before
    // its style; mitcad#4877): its fill and its borders.
    let own = cell_style(o)?;
    let _style = o.data.bl()?;
    if o.data.bl()? != 0 {
        let _flag = o.data.bl()?;
        let _width = o.data.bd()?;
        let _height = o.data.bd()?;
        o.h()?;
        let n = o.data.bl()?;
        let n = count(o, n, 8)?;
        for _ in 0..n {
            let d = &mut o.data;
            d.bd3()?;
            d.bd3()?;
            for _ in 0..4 {
                d.bd()?;
            }
            d.bl()?;
        }
    }
    let kind = if cell.block.is_some() { 2 } else { 1 };
    let g = &mut cell.g;
    g.i(171, kind);
    g.i(172, 0);
    g.i(173, 0);
    g.i(174, 0);
    // Its spans, as before R2010 (a merged range's are set after).
    g.i(175, 1);
    g.i(176, 1);
    g.r(145, rotation);
    if cell.block.is_some() {
        g.r(144, 1.0);
        if !attdefs.is_empty() {
            g.i(179, attdefs.len() as i64);
            for (attdef, index, value) in attdefs {
                g.i(179, i64::from(index));
                g.s(300, value);
                cell.attdefs.push(attdef);
            }
        }
    } else {
        cell.text = Some(text.unwrap_or_default());
    }
    content_overrides(&mut cell.g, format.as_ref(), &own);
    Ok(cell)
}

/// The properties a content format overrides (R2010 on) that a cell before
/// R2010 overrides too, each its flag in the format and in the cell: the
/// alignment (0x10, 0x01), the color (0x20, 0x08), the text style (0x40,
/// 0x10) and the height (0x80, 0x20). The specification's other flags of
/// a format: the data type 1, the data format 2, the rotation 4, the
/// block scale 8.
pub(crate) const FORMAT_OVERRIDES: [(i32, i64); 4] =
    [(0x10, 0x01), (0x20, 0x08), (0x40, 0x10), (0x80, 0x20)];

/// A cell's overrides (R2010 on) as before R2010, in the order
/// [`cell_overrides`] gives them: those of its content's format
/// ([`FORMAT_OVERRIDES`]: DXF's 170, 64, 140 and 7) and those of its own
/// style: its fill (283 and 63) and its borders' colors, line weights and
/// visibility; none when it overrides none of them.
fn content_overrides(g: &mut G, format: Option<&Format>, own: &CellStyle) {
    let mut flags = 0i64;
    if let Some(f) = format {
        for (bit, cell_bit) in FORMAT_OVERRIDES {
            if f.overrides & bit != 0 {
                flags |= cell_bit;
            }
        }
    }
    let fill = own.background.filter(|_| own.overrides & BACKGROUND != 0);
    if fill.is_some() {
        flags |= 0x02 | 0x04;
    }
    // The borders by CELL_BORDERS' order: top, right, bottom, left.
    let borders = [1, 2, 4, 8].map(|edge| own.borders.iter().find(|b| b.0 == edge));
    for (b, (color, weight, visible, _)) in borders.iter().zip(CELL_BORDERS) {
        let Some((_, b)) = b else {
            continue;
        };
        for (bit, cell_bit) in [
            (BORDER_COLOR, color),
            (BORDER_WEIGHT, weight),
            (BORDER_INVISIBLE, visible),
        ] {
            if b.overrides & bit != 0 {
                flags |= i64::from(cell_bit);
            }
        }
    }
    if flags == 0 {
        return;
    }
    g.i(91, flags);
    g.i(178, 0);
    if let Some(f) = format.filter(|_| flags & 0x01 != 0) {
        g.i(170, i64::from(f.alignment));
    }
    if let Some((color, filled)) = fill {
        g.i(283, i64::from(filled));
        color_groups(g, 63, color);
    }
    if let Some(f) = format {
        if flags & 0x08 != 0 {
            color_groups(g, 64, f.color);
        }
        if flags & 0x20 != 0 {
            g.r(140, f.height);
        }
    }
    for (b, (_, _, _, [color, weight, visible])) in borders.iter().zip(CELL_BORDERS) {
        let Some((_, b)) = b else {
            continue;
        };
        if b.overrides & BORDER_COLOR != 0 {
            color_groups(g, color, b.color);
        }
        if b.overrides & BORDER_WEIGHT != 0 {
            g.i(weight, i64::from(b.weight));
        }
        if b.overrides & BORDER_INVISIBLE != 0 {
            g.i(visible, i64::from(b.visible));
        }
    }
    if let Some(f) = format.filter(|_| flags & 0x10 != 0) {
        g.n(7, f.text_style);
    }
}

/// A `TABLESTYLE`: its description, flow, margins, whether its title and
/// header are left out, and its three rows' styles (data, title, header),
/// each its text style, height, alignment, colors and six borders.
pub(super) fn style(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    if o.v >= Version::R2010 {
        return cell_styles(o, g);
    }
    let v = o.v;
    g.s(100, "AcDbTableStyle");
    let description = o.text()?;
    g.s(3, description);
    let d = &mut o.data;
    let flow = d.bs()?;
    let flags = d.bs()?;
    let horizontal = d.bd()?;
    let vertical = d.bd()?;
    let no_title = d.bit()?;
    let no_header = d.bit()?;
    g.i(70, i64::from(flow));
    g.i(71, i64::from(flags));
    g.r(40, horizontal);
    g.r(41, vertical);
    g.i(280, i64::from(no_title));
    g.i(281, i64::from(no_header));
    for _ in 0..3 {
        let text_style = o.h()?;
        g.n(7, text_style);
        let d = &mut o.data;
        let height = d.bd()?;
        let alignment = d.bs()?;
        g.r(140, height);
        g.i(170, i64::from(alignment));
        let text_color = cmc(o)?;
        color_groups(g, 62, text_color);
        let fill = cmc(o)?;
        color_groups(g, 63, fill);
        let filled = o.data.bit()?;
        g.i(283, i64::from(filled));
        for k in 0..6 {
            let weight = o.data.bs()?;
            let visible = o.data.bit()?;
            let color = cmc(o)?;
            g.i(274 + k, i64::from(weight));
            g.i(284 + k, i64::from(visible));
            color_groups(g, 64 + k, color);
        }
        if v >= Version::R2007 {
            let data_type = o.data.bl()?;
            let unit_type = o.data.bl()?;
            let format = o.text()?;
            g.i(90, i64::from(data_type));
            g.i(91, i64::from(unit_type));
            g.s(1, format);
        }
    }
    o.at_data_end()?;
    Ok(())
}

/// A `TABLESTYLE` of R2010 or later: its description and flags, its
/// template, the table's own cell style (its margins the style's), then
/// its cell styles, each by its id (1 title, 2 header, 3 data), as DXF's
/// three rows (data, title, header). A row's borders in DXF's order: top,
/// inside horizontal, bottom, left, inside vertical, right.
fn cell_styles(o: &mut Obj, g: &mut G) -> Result<(), DwgError> {
    g.s(100, "AcDbTableStyle");
    let _version = o.data.rc()?;
    let description = o.text()?;
    let flags = o.data.bl()?;
    let _unknown = o.data.bl()?;
    let _template = o.h()?;
    let table = cell_style(o)?;
    let _id = o.data.bl()?;
    let _kind = o.data.bl()?;
    let _name = o.text()?;
    let n = o.data.bl()?;
    let n = count(o, n, 8)?;
    let mut styles: Vec<(i32, CellStyle)> = Vec::with_capacity(n.min(64));
    for _ in 0..n {
        let id = o.data.bl()?;
        let style = cell_style(o)?;
        let _id = o.data.bl()?;
        let _kind = o.data.bl()?;
        let _name = o.text()?;
        styles.push((id, style));
    }
    o.at_data_end()?;
    // The table's own cell style's margins, else its data cells' (a style
    // may keep them in either).
    let margins = table
        .margins
        .or_else(|| {
            styles
                .iter()
                .find(|(id, _)| *id == 3)
                .and_then(|(_, s)| s.margins)
        })
        .unwrap_or_default();
    g.s(3, description);
    // Its flow: from bottom to top when the table's own cell style says
    // so.
    g.i(70, i64::from(table.merge & BOTTOM_UP != 0));
    g.i(71, i64::from(flags));
    g.r(40, margins[1]);
    g.r(41, margins[0]);
    g.i(280, 0);
    g.i(281, 0);
    let none = CellStyle::default();
    for id in [3, 1, 2] {
        let style = styles
            .iter()
            .find(|(i, _)| *i == id)
            .map_or(&none, |(_, s)| s);
        let (text_style, height, alignment, color) = match &style.format {
            Some(f) => (f.text_style, f.height, f.alignment, f.color),
            None => (0, 0.0, 1, (256, None)),
        };
        g.n(7, text_style);
        g.r(140, height);
        g.i(170, i64::from(alignment));
        color_groups(g, 62, color);
        let (fill, filled) = style.background.unwrap_or(((0, None), false));
        color_groups(g, 63, fill);
        g.i(283, i64::from(filled));
        for (k, edge) in (0..).zip([1, 32, 4, 8, 16, 2]) {
            let border = style.borders.iter().find(|(e, _)| *e == edge);
            let (weight, visible, color) = match border {
                Some((_, b)) => (b.weight, b.visible, b.color),
                None => (-2, true, (0, None)),
            };
            g.i(274 + k, i64::from(weight));
            g.i(284 + k, i64::from(visible));
            color_groups(g, 64 + k, color);
        }
        let (data_type, unit_type, format) = match &style.format {
            Some(f) => (f.data_type, f.unit_type, f.format.clone()),
            None => (0, 0, String::new()),
        };
        g.i(90, i64::from(data_type));
        g.i(91, i64::from(unit_type));
        g.s(1, format);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::ObjectWriter;
    use crate::sample2d;
    use crate::to_dxf::frame;

    /// A table style's object (a class object of the 2D test drawing)
    /// holding what `write` writes after its common data, read up to
    /// there.
    fn object(v: Version, write: impl Fn(&mut ObjectWriter)) -> Vec<u8> {
        let mut w = ObjectWriter::new(v, 506, 0x69, false);
        w.data.bl(0).bit(true);
        if v >= Version::R2013 {
            w.data.bit(false);
        }
        w.h(4, 0x6A);
        write(&mut w);
        w.finish(false)
    }

    /// A typed value as R2007's tables store their cells': the text shown
    /// when there is one; else a string's or a general value's text (its
    /// byte count and its UTF-16 ending in a zero, as the sample drawings'
    /// fields store their strings); no data at all when the flags' first
    /// bit is set (a field's cell).
    #[test]
    fn a_typed_value_gives_its_text() {
        let v = Version::R2007;
        let bytes = object(v, |w| {
            let mut general: Vec<u8> = "A1".encode_utf16().flat_map(u16::to_le_bytes).collect();
            general.extend([0, 0]);
            w.data
                .bl(6)
                .bl(512)
                .bl(general.len() as i32)
                .bytes(&general);
            w.data.bl(0);
            w.text("");
            w.text("");
            let mut string: Vec<u8> = "B1".encode_utf16().flat_map(u16::to_le_bytes).collect();
            string.extend([0, 0]);
            w.data.bl(0).bl(4).bl(string.len() as i32).bytes(&string);
            w.data.bl(0);
            w.text("");
            w.text("");
            w.data.bl(3).bl(512).bl(0);
            w.text("");
            w.text("C1");
        });
        let mut o = frame::read(&bytes, 0, v, &sample2d::classes()).unwrap();
        frame::object_common(&mut o).unwrap();
        assert_eq!(value(&mut o).unwrap(), "A1");
        assert_eq!(value(&mut o).unwrap(), "B1");
        assert_eq!(value(&mut o).unwrap(), "C1");
        o.at_data_end().unwrap();
    }

    /// A cell's overrides of R2007: the alignment a BS (6, as the sample
    /// drawings' tables have it), then the fill; a text style's override
    /// has no data of its own (its handle follows the cell's), its top
    /// border's color, line weight and visibility follow the height.
    #[test]
    fn a_cell_s_overrides_read_in_their_flags_order() {
        let v = Version::R2007;
        let bytes = object(v, |w| {
            w.data.bl(3).rc(0).bs(6).bit(true);
        });
        let mut o = frame::read(&bytes, 0, v, &sample2d::classes()).unwrap();
        frame::object_common(&mut o).unwrap();
        let mut g = G::default();
        cell_overrides(&mut o, &mut g).unwrap();
        o.at_data_end().unwrap();
        assert!(g.0.contains(&(170, V::I(6))), "{g:?}");
        assert!(g.0.contains(&(283, V::I(1))), "{g:?}");

        let bytes = object(v, |w| {
            w.data.bl(0x10 | 0x20 | 0x40 | 0x400 | 0x4000).rc(0);
            w.data.bd(2.5).bs(3).bl(0).rc(0).bs(25).bs(1);
        });
        let mut o = frame::read(&bytes, 0, v, &sample2d::classes()).unwrap();
        frame::object_common(&mut o).unwrap();
        let mut g = G::default();
        assert_eq!(cell_overrides(&mut o, &mut g).unwrap() & 0x10, 0x10);
        o.at_data_end().unwrap();
        assert!(g.0.contains(&(140, V::R(2.5))), "{g:?}");
        assert!(g.0.contains(&(69, V::I(3))), "{g:?}");
        assert!(g.0.contains(&(279, V::I(25))), "{g:?}");
        assert!(g.0.contains(&(289, V::I(1))), "{g:?}");
    }
}
