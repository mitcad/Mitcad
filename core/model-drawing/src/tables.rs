// SPDX-License-Identifier: MIT
//! Tables on a drawing's views (mitcad#707 phase 3): a **hole table** of
//! the round holes a view sees end on, each tagged in the view (by size:
//! A1, A2, B1, …, or numbered) and listed with its place from an origin,
//! its size, depth and thread; and a **parts list** of the components a
//! view shows, numbered, each with its quantity and what the design says
//! of it, which the view's **balloons** refer to by number.
//!
//! A table is an annotation of its view ([`super::annotate::ViewAnnotation`]
//! with [`TableSettings`]): it is kept with the view, saved, undone and
//! copied as the other annotations are, and its rows are worked out from
//! the model whenever the sheet is drawn (`model-api/src/drawing_tables.rs`), so it
//! follows the design. This module draws a table from its rows, without
//! the model; its settings are part of the model's stored drawings
//! (`tables_def`, re-exported here, mitcad#777).

// The stored settings (mitcad#777: a part of the model's drawing
// definitions), under their old paths.
pub use mitcad_model::drawing::tables_def::*;

use super::P2;
use super::annotate::{Laid, group_bounds};
use super::sheet::{Anchor, Group, Pen, TextFace, font_size, text_width, text_width_in};

/// The height of a table's texts and of its rows, mm.
const TEXT: f64 = 2.5;
const ROW: f64 = 5.0;
/// The height of a table's title, mm.
const TITLE: f64 = 3.5;

/// The header of a column: a hole table's or a parts list's own, a
/// property's key in capitals.
pub fn header(column: &str) -> String {
    match column {
        "tag" => "TAG".to_owned(),
        "x" => "X".to_owned(),
        "y" => "Y".to_owned(),
        "size" => "SIZE".to_owned(),
        "depth" => "DEPTH".to_owned(),
        "thread" => "THREAD".to_owned(),
        "item" => "ITEM".to_owned(),
        "quantity" => "QTY".to_owned(),
        "name" => "NAME".to_owned(),
        "part_number" => "PART NUMBER".to_owned(),
        "description" => "DESCRIPTION".to_owned(),
        "material" => "MATERIAL".to_owned(),
        other => other
            .rsplit_once('/')
            .map_or(other, |(_, key)| key)
            .trim()
            .to_uppercase(),
    }
}

/// A table worked out from the model: its title, its columns' headers, its
/// rows' cells; what it draws on its view (a hole table's tags, at their
/// holes on the sheet) and where its X and Y are measured from (sheet).
/// Its columns' own widths and alignment and its body rows' least height
/// (mitcad#4704, [`TableData::formatted`]), where its header row lies and
/// how its headers are lettered (mitcad#5247): the defaults when left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableData {
    pub title: String,
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub tags: Vec<(P2, String)>,
    pub origin: Option<P2>,
    pub formats: Vec<ColumnFormat>,
    pub row_height: Option<f64>,
    pub header_row: HeaderRow,
    pub header_style: HeaderStyle,
    /// How it is split into blocks side by side (mitcad#5522): one block
    /// when left out.
    pub split: Option<TableSplit>,
    /// The labels of a last row of its own cells after its rows
    /// (mitcad#6963, an inspection table's final sign-off row), each cell
    /// with room to write in under its label: none for every other table.
    pub footer: Vec<String>,
}

impl TableData {
    /// Its headers, its columns' widths and alignment and its row height as
    /// its settings give them (mitcad#4704): `columns` are the keys of the
    /// columns it shows, in order. A header typed for a column replaces the
    /// column's own, as typed. Its header row's side and its headers'
    /// style too (mitcad#5247).
    pub fn formatted(mut self, settings: Option<&TableSettings>, columns: &[String]) -> Self {
        self.formats = columns
            .iter()
            .map(|c| settings.map(|s| s.column_format(c)).unwrap_or_default())
            .collect();
        self.header = columns
            .iter()
            .zip(&self.formats)
            .map(|(c, f)| f.header.clone().unwrap_or_else(|| header(c)))
            .collect();
        self.row_height = settings.and_then(|s| s.row_height);
        self.header_row = settings.map(|s| s.header_row).unwrap_or_default();
        self.header_style = settings.map(|s| s.header_style).unwrap_or_default();
        // Its blocks side by side (mitcad#5522).
        self.split = settings.and_then(TableSettings::split);
        self
    }

    /// Its headers' letters (mitcad#5247): bold and italic as its header
    /// style says (underlined headers are drawn with a line under them).
    pub fn header_face(&self) -> TextFace {
        TextFace {
            bold: self.header_style.bold,
            italic: self.header_style.italic,
        }
    }
}

/// The padding of a cell's text, left and right together, against its
/// table's scale, mm (mitcad#4704: what [`lay_out_table`] always kept).
const PADDING: f64 = 3.0;
/// The distance between the lines of a cell's wrapped text against its
/// table's scale, mm (1.6 times the letters' height).
const LINE_PITCH: f64 = 4.0;

/// The narrowest column a table of this scale draws, mm (mitcad#4704): its
/// padding and one wide letter. A narrower width typed is refused.
pub fn min_column_width(scale: f64) -> f64 {
    PADDING * scale + text_width("W", TEXT * scale)
}

/// The lowest row a table of this scale draws, mm (mitcad#4704): one line
/// of its letters with their room above and below, as its rows always
/// were. A lower row height typed is refused.
pub fn min_row_height(scale: f64) -> f64 {
    ROW * scale
}

/// Why a table's widths and row height cannot be drawn at this scale, if
/// they cannot (mitcad#4704): a column too narrow for its padding and a
/// letter, a row too low for a line of text. A length that is no length
/// (zero, negative, not a number) is the settings' check's to refuse.
pub fn check_fit(settings: &TableSettings, scale: f64) -> Result<(), String> {
    let length = |v: &f64| v.is_finite() && *v > 0.0;
    let narrowest = min_column_width(scale);
    if settings
        .column_formats
        .values()
        .filter_map(|f| f.width)
        .filter(length)
        .any(|w| w < narrowest - 1e-6)
    {
        return Err(format!(
            "a column is too narrow for its text and padding: it takes {} mm at least",
            round_up(narrowest)
        ));
    }
    let lowest = min_row_height(scale);
    if settings
        .row_height
        .filter(length)
        .is_some_and(|h| h < lowest - 1e-6)
    {
        return Err(format!(
            "a row is too low for its text and padding: it takes {} mm at least",
            round_up(lowest)
        ));
    }
    Ok(())
}

/// A length as a message names a least one: up to the next 0.01 mm.
fn round_up(mm: f64) -> f64 {
    (mm * 100.0 - 1e-6).ceil() / 100.0
}

/// A cell's text in lines no wider than `room` at letters of `height` in
/// this face (mitcad#4704; a bold header's wider letters, mitcad#5247):
/// broken between words, a word wider than the room broken between its
/// letters; a text that fits stays one line as it is.
fn wrap(text: &str, height: f64, face: TextFace, room: f64) -> Vec<String> {
    let fits = |s: &str| text_width_in(s, height, face) <= room + 1e-9;
    if !text.contains('\n') && fits(text) {
        return vec![text.to_owned()];
    }
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let joined = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if fits(&joined) {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if fits(word) {
                line = word.to_owned();
                continue;
            }
            for c in word.chars() {
                let mut longer = line.clone();
                longer.push(c);
                if !line.is_empty() && !fits(&longer) {
                    lines.push(std::mem::take(&mut line));
                    line.push(c);
                } else {
                    line = longer;
                }
            }
        }
        lines.push(line);
    }
    lines
}

/// A table's grid as it is drawn (mitcad#4704): its columns' widths, its
/// rows' heights (the header's first) and each row's cells in lines, mm on
/// the sheet.
struct Grid {
    columns: Vec<f64>,
    rows: Vec<f64>,
    cells: Vec<Vec<Vec<String>>>,
}

fn grid(data: &TableData, scale: f64) -> Grid {
    let text = TEXT * scale;
    let format = |i: usize| data.formats.get(i).cloned().unwrap_or_default();
    // A bold header is measured in its bold letters (mitcad#5247), so that
    // an Auto column fits it and a column of its own wraps it.
    let face = data.header_face();
    let columns: Vec<f64> = (0..data.header.len())
        .map(|i| match format(i).width {
            Some(width) => width.max(min_column_width(scale)),
            None => std::iter::once(text_width_in(&data.header[i], text, face))
                .chain(
                    data.rows
                        .iter()
                        .filter_map(|r| r.get(i))
                        .map(|cell| text_width(cell, text)),
                )
                .map(|width| width + PADDING * scale)
                .fold(8.0 * scale, f64::max),
        })
        .collect();
    let cells: Vec<Vec<Vec<String>>> = std::iter::once(&data.header)
        .chain(data.rows.iter())
        .enumerate()
        .map(|(r, row)| {
            let face = if r == 0 { face } else { TextFace::default() };
            (0..columns.len())
                .map(|i| {
                    let cell = row.get(i).map_or("", String::as_str);
                    match format(i).width {
                        // A width of its own: its texts wrap to it.
                        Some(_) => wrap(cell, text, face, columns[i] - PADDING * scale),
                        None => vec![cell.to_owned()],
                    }
                })
                .collect()
        })
        .collect();
    let rows = cells
        .iter()
        .enumerate()
        .map(|(r, row)| {
            let lines = row.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let needed = ROW * scale + (lines - 1) as f64 * LINE_PITCH * scale;
            let own = if r > 0 {
                data.row_height.unwrap_or(0.0)
            } else {
                0.0
            };
            needed.max(own)
        })
        .collect();
    Grid {
        columns,
        rows,
        cells,
    }
}

/// Where a table's grid lies on the sheet (mitcad#4704), mm: the x of each
/// of its columns' borders from its left to its right side, and the y of
/// its top and its bottom; what a drag of a column's border on the sheet
/// takes.
#[derive(Debug, Clone, PartialEq)]
pub struct TableEdges {
    pub x: Vec<f64>,
    pub top: f64,
    pub bottom: f64,
}

/// How far under its place a table's grid starts (mitcad#5427), mm: its
/// title's height and the gap under it at this scale, or nothing when it
/// has no title, so that a table without a title is placed by its grid's
/// upper left corner.
pub fn title_room(titled: bool, scale: f64) -> f64 {
    if titled { (TITLE + 2.0) * scale } else { 0.0 }
}

/// The grid's edges of a table drawn at `place` at this scale: under its
/// title (none when it was cleared, mitcad#5427) from its upper left
/// corner, or with its header row at the bottom up from its lower left
/// corner (mitcad#5247). A split table's (mitcad#5522): its first block's.
pub fn table_edges(data: &TableData, place: P2, scale: f64) -> TableEdges {
    let g = grid(data, scale);
    let blocks = blocks(data, &g, place);
    block_edges(&g, &blocks[0], data, place, scale)
}

/// The edges of each block of a table drawn at `place` at this scale
/// (mitcad#5522), the first block's first: one block when it is not split
/// or its body rows fit in one.
pub fn table_block_edges(data: &TableData, place: P2, scale: f64) -> Vec<TableEdges> {
    let g = grid(data, scale);
    blocks(data, &g, place)
        .iter()
        .map(|b| block_edges(&g, b, data, place, scale))
        .collect()
}

/// A block of a table as it is drawn (mitcad#5522): its rows by their
/// index in the grid (the header's, 0, first when it has it) and the x of
/// its left side.
struct Block {
    rows: Vec<usize>,
    left: f64,
}

impl Block {
    /// Its rows' heights, in its order.
    fn heights(&self, g: &Grid) -> Vec<f64> {
        self.rows.iter().map(|&r| g.rows[r]).collect()
    }
}

/// A table's grid cut into its blocks (mitcad#5522), never none: the whole
/// grid at `place` when it is not split or its body rows fit in one block;
/// else blocks of `split.rows` body rows, each with the header row when
/// Repeat Header is on (the first always), the first at `place` and each
/// next one beside the one before it to the split's side, its gap apart.
/// Every block takes the grid's columns, as wide in each.
fn blocks(data: &TableData, g: &Grid, place: P2) -> Vec<Block> {
    let body = g.rows.len().saturating_sub(1);
    let per = data
        .split
        .map(|s| s.rows as usize)
        .filter(|n| *n > 0 && *n < body);
    let (Some(per), Some(split)) = (per, data.split) else {
        return vec![Block {
            rows: (0..g.rows.len()).collect(),
            left: place[0],
        }];
    };
    let width: f64 = g.columns.iter().sum();
    let step = width + split.gap.max(0.0);
    (0..body.div_ceil(per))
        .map(|k| {
            let header = (k == 0 || split.repeat_header).then_some(0);
            let first = 1 + k * per;
            let last = (1 + (k + 1) * per).min(1 + body);
            let offset = k as f64 * step;
            Block {
                rows: header.into_iter().chain(first..last).collect(),
                left: match split.side {
                    SplitSide::Left => place[0] - offset,
                    SplitSide::Right => place[0] + offset,
                },
            }
        })
        .collect()
}

/// The height of a footer cell's label, mm (mitcad#6963).
const FOOTER_LABEL: f64 = 2.0;

/// The cells of a table's footer on the sheet (mitcad#6963), in the order
/// of its labels, each by its lower left and upper right corner: as wide
/// together as the table, after its last block's last row (under it, or
/// over it with the header row at the bottom), on as many lines as its
/// labels need, each cell two rows high. None without a footer.
fn footer_of(data: &TableData, g: &Grid, blocks: &[Block], place: P2, scale: f64) -> Vec<[P2; 2]> {
    let count = data.footer.len();
    let Some(last) = blocks.last().filter(|_| count > 0 && !g.columns.is_empty()) else {
        return Vec::new();
    };
    let width: f64 = g.columns.iter().sum();
    let needed = data
        .footer
        .iter()
        .map(|label| text_width(label, FOOTER_LABEL * scale) + PADDING * scale)
        .fold(0.0, f64::max);
    // Every line with as many cells: 6, 3, 2 or 1 of six.
    let per = (1..=count)
        .rev()
        .find(|k| count.is_multiple_of(*k) && *k as f64 * needed <= width)
        .unwrap_or(1);
    let lines = count / per;
    let (cell, height) = (width / per as f64, 2.0 * ROW * scale);
    let edges = block_edges(g, last, data, place, scale);
    let top = match data.header_row {
        HeaderRow::Top => edges.bottom,
        HeaderRow::Bottom => edges.top + lines as f64 * height,
    };
    (0..count)
        .map(|i| {
            let x = last.left + (i % per) as f64 * cell;
            let y = top - (i / per) as f64 * height;
            [[x, y - height], [x + cell, y]]
        })
        .collect()
}

/// Where the cells of a table drawn at `place` at this scale lie on the
/// sheet (mitcad#6963), each by its lower left and upper right corner: its
/// body rows' in the order of its rows, by column, and its footer's.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableCells {
    pub rows: Vec<Vec<[P2; 2]>>,
    pub footer: Vec<[P2; 2]>,
}

/// [`TableCells`] of a table.
pub fn table_cells(data: &TableData, place: P2, scale: f64) -> TableCells {
    let g = grid(data, scale);
    let blocks = blocks(data, &g, place);
    let titled = !data.title.trim().is_empty();
    let mut rows = vec![Vec::new(); data.rows.len()];
    for block in &blocks {
        let heights = block.heights(&g);
        let (tops, _, _) = row_tops(&heights, data.header_row, titled, place, scale);
        for ((&r, height), top) in block.rows.iter().zip(&heights).zip(tops) {
            // The header's row is 0.
            let Some(cells) = r.checked_sub(1).and_then(|r| rows.get_mut(r)) else {
                continue;
            };
            let mut x = block.left;
            for w in &g.columns {
                cells.push([[x, top - height], [x + w, top]]);
                x += w;
            }
        }
    }
    TableCells {
        rows,
        footer: footer_of(data, &g, &blocks, place, scale),
    }
}

/// How far under the top of a footer's cell the room to write in starts,
/// mm at this scale: under its label.
pub fn footer_label_room(scale: f64) -> f64 {
    (FOOTER_LABEL + 1.5) * scale
}

/// A block's edges (mitcad#5522): its columns' borders from its left side
/// and its rows from the table's place, every block hanging from the same
/// top (header row on top) or standing on the same bottom (at the bottom).
fn block_edges(g: &Grid, block: &Block, data: &TableData, place: P2, scale: f64) -> TableEdges {
    let mut x = vec![block.left];
    for w in &g.columns {
        x.push(x[x.len() - 1] + w);
    }
    let titled = !data.title.trim().is_empty();
    let (_, top, bottom) = row_tops(&block.heights(g), data.header_row, titled, place, scale);
    TableEdges { x, top, bottom }
}

/// Where a grid's rows lie on the sheet (mitcad#5247): the top of each of
/// its rows in the grid's order (the header's first), and the grid's top
/// and bottom. With the header row on top the grid hangs under the title
/// (its room only when `titled`, mitcad#5427) from `place`, its rows
/// downward in order; at the bottom it stands on `place`, the header
/// lowest and the body rows upward in order, the first right over the
/// header.
fn row_tops(
    rows: &[f64],
    header_row: HeaderRow,
    titled: bool,
    place: P2,
    scale: f64,
) -> (Vec<f64>, f64, f64) {
    let total: f64 = rows.iter().sum();
    let mut tops = Vec::with_capacity(rows.len());
    match header_row {
        HeaderRow::Top => {
            let top = place[1] - title_room(titled, scale);
            let mut y = top;
            for height in rows {
                tops.push(y);
                y -= height;
            }
            (tops, top, top - total)
        }
        HeaderRow::Bottom => {
            let bottom = place[1];
            let mut y = bottom;
            for height in rows {
                y += height;
                tops.push(y);
            }
            (tops, bottom + total, bottom)
        }
    }
}

/// Where a table's place goes when its header row is moved to `to`
/// (mitcad#5247), so that its grid's lower left corner stays where it is
/// and the table does not jump on the sheet: `edges` as it is drawn now,
/// `scale` its letters' (the grid is as high either way), `titled` whether
/// the table draws a title once moved (its room over the grid, mitcad#5427).
pub fn place_keeping_corner(edges: &TableEdges, to: HeaderRow, titled: bool, scale: f64) -> P2 {
    let x = edges.x.first().copied().unwrap_or_default();
    match to {
        HeaderRow::Bottom => [x, edges.bottom],
        HeaderRow::Top => [x, edges.top + title_room(titled, scale)],
    }
}

/// How far under its baseline an underlined header's line lies, per em
/// (mitcad#5247: Helvetica's underline position); the line is the thin
/// pen, about as thick as Helvetica's underline.
const UNDERLINE_BELOW: f64 = 0.1;

/// Orders cells as a table sorts them: numbers by value, tags (letters,
/// then a number: A2, AA1) by their letters, shorter first, and then their
/// numbers, other text alphabetically.
///
/// A total order (a sort may panic without one): the kind first, numbers
/// before tags before other text, then within the kind, then the texts as
/// they are.
pub fn compare_cells(a: &str, b: &str) -> std::cmp::Ordering {
    enum Cell {
        Number(f64),
        Tag(usize, String, u64),
        Text(String),
    }
    fn cell(s: &str) -> Cell {
        if let Ok(x) = s.trim().parse::<f64>()
            && x.is_finite()
        {
            return Cell::Number(x);
        }
        // A number with a decimal comma (a drawing's Decimal Separator,
        // mitcad#4118) by its value too.
        let trimmed = s.trim();
        if trimmed.matches(',').count() == 1
            && !trimmed.contains('.')
            && let Ok(x) = trimmed.replace(',', ".").parse::<f64>()
            && x.is_finite()
        {
            return Cell::Number(x);
        }
        let letters: String = s.chars().take_while(|c| c.is_ascii_uppercase()).collect();
        let digits = &s[letters.len()..];
        if !letters.is_empty()
            && !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit())
            && let Ok(n) = digits.parse::<u64>()
        {
            return Cell::Tag(letters.len(), letters, n);
        }
        Cell::Text(s.to_lowercase())
    }
    let kind = |c: &Cell| match c {
        Cell::Number(_) => 0,
        Cell::Tag(..) => 1,
        Cell::Text(_) => 2,
    };
    let (x, y) = (cell(a), cell(b));
    let within = match (&x, &y) {
        (Cell::Number(p), Cell::Number(q)) => p.total_cmp(q),
        (Cell::Tag(lp, sp, np), Cell::Tag(lq, sq, nq)) => (lp, sp, np).cmp(&(lq, sq, nq)),
        (Cell::Text(p), Cell::Text(q)) => p.cmp(q),
        _ => std::cmp::Ordering::Equal,
    };
    kind(&x).cmp(&kind(&y)).then(within).then_with(|| a.cmp(b))
}

/// Draws a table (its group `A<id>` of class `class`) with its upper left
/// corner at `place`: its title, then its header and rows in cells as wide
/// as their texts, then on its view its tags and the cross of its origin.
/// With its header row at the bottom (mitcad#5247) `place` is its lower
/// left corner: its header the lowest row, its body rows above it in their
/// order, its title over them, so that it grows upward. Its headers in
/// their style's letters, an underlined one with a line under it.
/// Without a title (an empty one, mitcad#5427) its grid's upper left
/// corner is at `place` (header row on top).
/// Split after a number of body rows (mitcad#5522), it is drawn in blocks
/// side by side, each a grid of its own with the same columns: the first
/// at `place`, the others beside it to the split's side, every one hanging
/// from the first one's top (header row on top) or standing on its bottom.
/// `scale`: its letters and rows against their usual size (its own
/// letters' height or its drawing's over 3.5 mm, mitcad#729).
pub fn lay_out_table(
    id: u32,
    class: &'static str,
    data: &TableData,
    place: P2,
    scale: f64,
) -> Laid {
    let (title, text, row) = (TITLE * scale, TEXT * scale, ROW * scale);
    let mut g = Group::new(class);
    g.id = Some(format!("A{id}"));
    let titled = !data.title.trim().is_empty();
    // Its columns as wide as their texts or as their own widths, its rows
    // as high as their lines or their own height (mitcad#4704).
    // A split table (mitcad#5522): the grid worked out once over all its
    // rows, so that every block has the same columns, then cut into its
    // blocks; the title over the first.
    let laid_grid = grid(data, scale);
    let blocks = blocks(data, &laid_grid, place);
    let mut top = block_edges(&laid_grid, &blocks[0], data, place, scale).top;
    // Its footer (mitcad#6963): over the rows with the header row at the
    // bottom, the title then over it where it stands on the first block.
    let footer = footer_of(data, &laid_grid, &blocks, place, scale);
    if data.header_row == HeaderRow::Bottom && blocks.len() == 1 {
        top = footer.iter().map(|cell| cell[1][1]).fold(top, f64::max);
    }
    let Grid {
        columns,
        rows,
        cells,
    } = laid_grid;
    // The title over the grid; a cleared one (mitcad#5427) draws no text
    // and keeps no room.
    if titled {
        let baseline = match data.header_row {
            HeaderRow::Top => place[1] - title,
            HeaderRow::Bottom => top + 2.0 * scale,
        };
        g.text(
            [place[0], baseline],
            title,
            0.0,
            Anchor::Start,
            data.title.clone(),
        );
    }
    let width: f64 = columns.iter().sum();
    let face = data.header_face();
    for block in blocks.iter().filter(|_| !columns.is_empty()) {
        let left = block.left;
        let heights: Vec<f64> = block.rows.iter().map(|&r| rows[r]).collect();
        let (tops, top, bottom) = row_tops(&heights, data.header_row, titled, place, scale);
        g.rect(Pen::Thin, [left, bottom], [left + width, top]);
        let mut x = left;
        for (i, w) in columns.iter().enumerate() {
            if i > 0 {
                g.line(Pen::Thin, [x, bottom], [x, top]);
            }
            x += w;
        }
        for (nth, ((&r, height), y)) in block.rows.iter().zip(&heights).zip(tops).enumerate() {
            let lines = &cells[r];
            // The line between it and the row before it in its block: over
            // it with the header on top, under it with the header at the
            // bottom.
            if nth > 0 {
                let between = match data.header_row {
                    HeaderRow::Top => y,
                    HeaderRow::Bottom => y - height,
                };
                g.line(Pen::Thin, [left, between], [left + width, between]);
            }
            let header = r == 0;
            let letters = if header { face } else { TextFace::default() };
            let mut x = left;
            for (i, w) in columns.iter().enumerate() {
                let cell = &lines[i];
                // Its lines in the middle of a row taller than they need.
                let needed = row + (cell.len().max(1) - 1) as f64 * LINE_PITCH * scale;
                let first = y - (height - needed) / 2.0 - row + 1.5 * scale
                    - (cell.len().max(1) - 1) as f64 * LINE_PITCH * scale;
                let (at, anchor) = match data.formats.get(i).map(|f| f.align).unwrap_or_default() {
                    CellAlign::Left => (x + 1.5 * scale, Anchor::Start),
                    CellAlign::Center => (x + w / 2.0, Anchor::Middle),
                    CellAlign::Right => (x + w - 1.5 * scale, Anchor::End),
                };
                for (k, line) in cell.iter().enumerate() {
                    if line.is_empty() {
                        continue;
                    }
                    let n = (cell.len() - 1 - k) as f64;
                    let baseline = first + n * LINE_PITCH * scale;
                    g.styled_text([at, baseline], text, 0.0, anchor, line.clone(), letters);
                    // An underlined header (mitcad#5247): a line under each
                    // of its lines, as wide as its letters and aligned
                    // with them.
                    if header && data.header_style.underline {
                        let long = text_width_in(line, text, letters);
                        let start = match anchor {
                            Anchor::Start => at,
                            Anchor::Middle => at - long / 2.0,
                            Anchor::End => at - long,
                        };
                        let under = baseline - UNDERLINE_BELOW * font_size(text);
                        g.line(Pen::Thin, [start, under], [start + long, under]);
                    }
                }
                x += w;
            }
        }
    }
    for (label, [min, max]) in data.footer.iter().zip(footer) {
        g.rect(Pen::Thin, min, max);
        let small = FOOTER_LABEL * scale;
        g.text(
            [min[0] + 1.5 * scale, max[1] - scale - small],
            small,
            0.0,
            Anchor::Start,
            label.clone(),
        );
    }
    for (at, tag) in &data.tags {
        g.text(*at, text, 0.0, Anchor::Start, tag.clone());
    }
    if let Some(o) = data.origin {
        g.items.push(super::sheet::Item::Arc {
            pen: Pen::Thin,
            center: o,
            radius: 1.2,
            start: 0.0,
            end: std::f64::consts::TAU,
        });
        g.line(Pen::Thin, [o[0] - 2.0, o[1]], [o[0] + 2.0, o[1]]);
        g.line(Pen::Thin, [o[0], o[1] - 2.0], [o[0], o[1] + 2.0]);
    }
    let bounds = group_bounds(&g);
    Laid {
        group: g,
        bounds,
        ends: None,
    }
}

/// The height of a tag's text beside its hole, mm.
pub const TAG_TEXT: f64 = TEXT;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Item;

    #[test]
    fn a_table_is_drawn_in_cells_under_its_title() {
        let data = TableData {
            title: "HOLES (mm)".to_owned(),
            header: vec!["TAG".to_owned(), "SIZE".to_owned()],
            rows: vec![
                vec!["A1".to_owned(), "Ø6.6".to_owned()],
                vec!["A2".to_owned(), "Ø6.6".to_owned()],
            ],
            tags: vec![([50.0, 50.0], "A1".to_owned())],
            origin: Some([10.0, 10.0]),
            ..TableData::default()
        };
        let laid = lay_out_table(3, "hole-table", &data, [100.0, 150.0], 1.0);
        assert_eq!(laid.group.id.as_deref(), Some("A3"));
        let texts: Vec<&str> = laid
            .group
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            [
                "HOLES (mm)",
                "TAG",
                "SIZE",
                "A1",
                "Ø6.6",
                "A2",
                "Ø6.6",
                "A1"
            ]
        );
        // Its upper left corner where it was put.
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(near(laid.bounds.min[0], 10.0 - 2.0));
        assert!(laid.bounds.max[1] <= 150.0 + 1e-6);
        // Three rows of 5 mm in one frame, 5.5 mm under the place for the
        // title.
        let items = &laid.group.items;
        let frames: Vec<&Vec<P2>> = items
            .iter()
            .filter_map(|i| match i {
                Item::Polyline {
                    points,
                    closed: true,
                    ..
                } => Some(points),
                _ => None,
            })
            .collect();
        let [frame] = frames[..] else {
            panic!("one frame: {items:?}")
        };
        let ([left, bottom], [right, top]) = (frame[0], frame[2]);
        assert!(near(left, 100.0) && near(bottom, 129.5), "{frame:?}");
        assert!(right > left && near(top, 144.5), "{frame:?}");
        // The lines between its cells: one between the columns, from the
        // frame's bottom to its top, two between the rows, from side to
        // side (the origin's cross lies left of the frame).
        let within: Vec<(P2, P2)> = items
            .iter()
            .filter_map(|i| match i {
                Item::Line { a, b, .. } if a[0] > left - 1e-6 => Some((*a, *b)),
                _ => None,
            })
            .collect();
        let (upright, level): (Vec<_>, Vec<_>) = within.iter().partition(|(a, b)| near(a[0], b[0]));
        let [(a, b)] = upright[..] else {
            panic!("one line between the columns: {within:?}")
        };
        assert!(a[0] > left + 1.0 && a[0] < right - 1.0, "{a:?}");
        assert!(near(a[1].min(b[1]), bottom) && near(a[1].max(b[1]), top));
        let mut heights: Vec<f64> = level.iter().map(|(a, _)| a[1]).collect();
        heights.sort_by(f64::total_cmp);
        assert_eq!(heights.len(), 2, "{within:?}");
        assert!(near(heights[0], 134.5) && near(heights[1], 139.5));
        for (a, b) in level {
            assert!(near(a[1], b[1]), "{a:?} {b:?}");
            assert!(near(a[0].min(b[0]), left) && near(a[0].max(b[0]), right));
        }
    }

    #[test]
    fn settings_are_checked_and_cells_sorted() {
        let mut settings = TableSettings::at([10.0, 20.0]);
        settings.check(true).unwrap();
        settings.check(false).unwrap();
        assert_eq!(settings.shown_columns(true), HOLE_COLUMNS);
        assert_eq!(settings.shown_columns(false), PARTS_DEFAULT);
        settings.columns = vec!["tag".to_owned(), "colour".to_owned()];
        assert!(settings.check(true).unwrap_err().contains("not colour"));
        settings.check(false).unwrap();
        settings.sort = Some("colour".to_owned());
        settings.check(false).unwrap();
        settings.sort = Some("weight".to_owned());
        assert!(settings.check(false).unwrap_err().contains("to sort by"));
        // Its own columns again: the levels are what is wrong for holes.
        settings.sort = None;
        settings.columns.clear();
        settings.levels = Levels::Parts;
        assert!(settings.check(true).unwrap_err().contains("no levels"));
        assert_eq!(header("Shop/Supplier"), "SUPPLIER");
        assert_eq!(header("part_number"), "PART NUMBER");
        let mut cells = vec!["B1", "A10", "A2", "AA1"];
        cells.sort_by(|a, b| compare_cells(a, b));
        assert_eq!(cells, ["A2", "A10", "B1", "AA1"]);
        let mut numbers = vec!["12.5", "4", "-3"];
        numbers.sort_by(|a, b| compare_cells(a, b));
        assert_eq!(numbers, ["-3", "4", "12.5"]);
        let mut names = vec!["Plate", "pin", "Bracket"];
        names.sort_by(|a, b| compare_cells(a, b));
        assert_eq!(names, ["Bracket", "pin", "Plate"]);
    }

    /// The texts of a laid table with where and how they are anchored.
    fn placed(laid: &Laid) -> Vec<(String, P2, Anchor)> {
        laid.group
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text {
                    text, at, anchor, ..
                } => Some((text.clone(), *at, *anchor)),
                _ => None,
            })
            .collect()
    }

    fn bom() -> TableData {
        TableData {
            title: "BILL OF MATERIALS".to_owned(),
            header: vec![
                "ITEM".to_owned(),
                "DESCRIPTION".to_owned(),
                "PART NUMBER".to_owned(),
            ],
            rows: vec![vec![
                "1".to_owned(),
                "Mounting bracket for the left side panel".to_owned(),
                "PN0123456789ABCDEFGHIJ".to_owned(),
            ]],
            ..TableData::default()
        }
    }

    #[test]
    fn columns_take_their_own_width_alignment_and_header() {
        // Default formatting: the layout as it always was.
        let plain = bom();
        let default = lay_out_table(1, "parts-list", &plain, [0.0, 100.0], 1.0);
        let keys = ["item", "description", "part_number"].map(str::to_owned);
        let unformatted = plain.clone().formatted(None, &keys);
        assert_eq!(unformatted.header, plain.header);
        let same = TableData {
            formats: vec![ColumnFormat::default(); 3],
            ..bom()
        };
        let again = lay_out_table(1, "parts-list", &same, [0.0, 100.0], 1.0);
        assert_eq!(placed(&again), placed(&default));
        assert_eq!(again.group.items, default.group.items);
        let edges = table_edges(&plain, [0.0, 100.0], 1.0);
        assert_eq!(edges.x.len(), 4);
        assert!((edges.top - (100.0 - 3.5 - 2.0)).abs() < 1e-9);
        assert!((edges.top - edges.bottom - 10.0).abs() < 1e-9);

        // ITEM centred and renamed, the description 30 mm wide at the
        // right, the part number 20 mm wide: their texts wrap, the
        // unbroken part number between its letters, and the row grows.
        let mut settings = TableSettings::at([0.0, 100.0]);
        settings.column_formats.insert(
            "item".to_owned(),
            ColumnFormat {
                align: CellAlign::Center,
                header: Some("CÓDIGO".to_owned()),
                ..ColumnFormat::default()
            },
        );
        settings.column_formats.insert(
            "description".to_owned(),
            ColumnFormat {
                width: Some(30.0),
                align: CellAlign::Right,
                header: Some("DESCRIÇÃO".to_owned()),
            },
        );
        settings.column_formats.insert(
            "part_number".to_owned(),
            ColumnFormat {
                width: Some(30.0),
                ..ColumnFormat::default()
            },
        );
        settings.row_height = Some(7.0);
        settings.check(false).unwrap();
        let columns = ["item", "description", "part_number"].map(str::to_owned);
        let data = TableData {
            header: Vec::new(),
            ..bom()
        }
        .formatted(Some(&settings), &columns);
        assert_eq!(data.header, ["CÓDIGO", "DESCRIÇÃO", "PART NUMBER"]);
        let laid = lay_out_table(1, "parts-list", &data, [0.0, 100.0], 1.0);
        let edges = table_edges(&data, [0.0, 100.0], 1.0);
        assert!((edges.x[2] - edges.x[1] - 30.0).abs() < 1e-9);
        assert!((edges.x[3] - edges.x[2] - 30.0).abs() < 1e-9);
        let texts = placed(&laid);
        let item = texts.iter().find(|t| t.0 == "1").unwrap();
        assert_eq!(item.2, Anchor::Middle);
        assert!((item.1[0] - (edges.x[0] + edges.x[1]) / 2.0).abs() < 1e-9);
        let header = texts.iter().find(|t| t.0 == "DESCRIÇÃO").unwrap();
        assert_eq!(header.2, Anchor::End);
        assert!((header.1[0] - (edges.x[2] - 1.5)).abs() < 1e-9);
        // Every word of the description shown, each line within its column.
        let description: Vec<&(String, P2, Anchor)> = texts
            .iter()
            .filter(|t| t.2 == Anchor::End && t.0 != "DESCRIÇÃO")
            .collect();
        assert!(description.len() > 1, "{texts:?}");
        assert_eq!(
            description
                .iter()
                .map(|t| t.0.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            "Mounting bracket for the left side panel"
        );
        for line in &description {
            assert!(
                text_width(&line.0, TEXT) <= 30.0 - PADDING + 1e-9,
                "{line:?}"
            );
        }
        // The part number in pieces, all of it, in order.
        let pieces: Vec<&str> = texts
            .iter()
            .filter(|t| (t.1[0] - (edges.x[2] + 1.5)).abs() < 1e-9 && t.0 != "PART NUMBER")
            .map(|t| t.0.as_str())
            .collect();
        assert!(pieces.len() > 1, "{texts:?}");
        assert_eq!(pieces.concat(), "PN0123456789ABCDEFGHIJ");
        // The body row as high as its lines, more than its own 7 mm.
        let lines = description.len().max(pieces.len());
        let body = edges.top - edges.bottom - 5.0;
        assert!((body - (5.0 + (lines - 1) as f64 * LINE_PITCH)).abs() < 1e-9);
        // The texts stay inside the table.
        for t in &texts[1..] {
            assert!(t.1[1] > edges.bottom && t.1[1] < edges.top, "{t:?}");
        }

        // A short row grows to its own height, its text in the middle.
        let short = TableData {
            rows: vec![vec!["1".to_owned(), "Pin".to_owned(), "P1".to_owned()]],
            header: Vec::new(),
            ..bom()
        }
        .formatted(Some(&settings), &columns);
        let edges = table_edges(&short, [0.0, 100.0], 1.0);
        assert!((edges.top - edges.bottom - 12.0).abs() < 1e-9);
        let laid = lay_out_table(1, "parts-list", &short, [0.0, 100.0], 1.0);
        let pin = placed(&laid).into_iter().find(|t| t.0 == "Pin").unwrap();
        let row_top = edges.top - 5.0;
        assert!((pin.1[1] - (row_top - 1.0 - 1.0 - 2.5)).abs() < 1e-9);
    }

    #[test]
    fn widths_and_heights_too_small_for_their_text_are_refused() {
        let mut settings = TableSettings::at([0.0, 0.0]);
        settings.column_formats.insert(
            "name".to_owned(),
            ColumnFormat {
                width: Some(min_column_width(1.0)),
                ..ColumnFormat::default()
            },
        );
        settings.row_height = Some(5.0);
        check_fit(&settings, 1.0).unwrap();
        assert!(
            check_fit(&settings, 2.0)
                .unwrap_err()
                .contains("too narrow for its text")
        );
        settings.column_formats.clear();
        assert!(
            check_fit(&settings, 1.2)
                .unwrap_err()
                .contains("too low for its text")
        );
        // Not lengths, or a header of nothing: the check refuses them.
        settings.row_height = Some(f64::NAN);
        assert!(settings.check(false).unwrap_err().contains("row height"));
        settings.row_height = None;
        settings.column_formats.insert(
            "tag".to_owned(),
            ColumnFormat {
                header: Some("  ".to_owned()),
                ..ColumnFormat::default()
            },
        );
        assert!(settings.check(true).unwrap_err().contains("header"));
        settings.column_formats.insert(
            "tag".to_owned(),
            ColumnFormat {
                width: Some(-1.0),
                ..ColumnFormat::default()
            },
        );
        assert!(settings.check(true).unwrap_err().contains("width"));
        settings.column_formats.clear();
        settings.column_formats.insert(
            "colour".to_owned(),
            ColumnFormat {
                align: CellAlign::Right,
                ..ColumnFormat::default()
            },
        );
        assert!(settings.check(true).unwrap_err().contains("cannot show"));
        settings.check(false).unwrap();
        // Saved without what is left out; read back the same.
        let text = serde_json::to_string(&settings).unwrap();
        assert!(!text.contains("row_height") && !text.contains("width"));
        assert_eq!(
            serde_json::from_str::<TableSettings>(&text).unwrap(),
            settings
        );
        let old: TableSettings = serde_json::from_str(r#"{"place": [1, 2]}"#).unwrap();
        assert!(old.column_formats.is_empty() && old.row_height.is_none());
    }

    #[test]
    fn mixed_cells_sort_in_a_total_order() {
        // Numbers, tags and other text mixed (mitcad#707 review: "25" <
        // "100" < "1a-2" < "25" was a cycle, and a sort may panic on one).
        let base = [
            "25", "100", "1a-2", "A2", "A10", "AA1", "-3", "Ø6.6", "x", "X", "", "B1", "1e400",
            "nan", "M8", "12.5", "Pin", "pin", "007", "7", "A02", "Z9",
        ];
        let mut cells: Vec<&str> = base.iter().chain(base.iter()).copied().collect();
        assert!(cells.len() > 20);
        for a in &cells {
            assert_eq!(compare_cells(a, a), std::cmp::Ordering::Equal);
            for b in &cells {
                assert_eq!(
                    compare_cells(a, b),
                    compare_cells(b, a).reverse(),
                    "{a} {b}"
                );
                for c in &cells {
                    if compare_cells(a, b).is_le() && compare_cells(b, c).is_le() {
                        assert!(compare_cells(a, c).is_le(), "{a} <= {b} <= {c}");
                    }
                }
            }
        }
        cells.sort_by(|a, b| compare_cells(a, b));
        assert!(cells.windows(2).all(|w| compare_cells(w[0], w[1]).is_le()));
        // Numbers first, by value; then tags; then text.
        assert_eq!(&cells[..2], ["-3", "-3"]);
        assert!(cells.iter().position(|c| *c == "A2") < cells.iter().position(|c| *c == "1a-2"));
        assert!(cells.iter().position(|c| *c == "25") < cells.iter().position(|c| *c == "100"));
    }

    #[test]
    fn a_table_without_a_title_starts_its_grid_at_its_place() {
        // mitcad#5427: an empty title draws no text and keeps no room; a
        // title of spaces is none either.
        let titled = bom();
        for title in ["", "   "] {
            let data = TableData {
                title: title.to_owned(),
                ..bom()
            };
            for scale in [1.0, 2.0] {
                let laid = lay_out_table(4, "parts-list", &data, [20.0, 100.0], scale);
                let texts = placed(&laid);
                assert!(texts.iter().all(|t| !t.0.trim().is_empty()), "{texts:?}");
                assert!(!texts.iter().any(|t| t.0 == "BILL OF MATERIALS"));
                let edges = table_edges(&data, [20.0, 100.0], scale);
                assert!((edges.top - 100.0).abs() < 1e-9, "{edges:?}");
                assert!((laid.bounds.max[1] - 100.0).abs() < 1e-9);
                // As the titled table's grid, only higher by the title's
                // room: the same columns and rows.
                let with = table_edges(&titled, [20.0, 100.0], scale);
                assert_eq!(edges.x, with.x);
                assert!((with.top - (100.0 - title_room(true, scale))).abs() < 1e-9);
                assert!(((edges.top - edges.bottom) - (with.top - with.bottom)).abs() < 1e-9);
            }
        }
        assert_eq!(title_room(false, 3.0), 0.0);
        assert!((title_room(true, 1.0) - 5.5).abs() < 1e-9);
        // The stored setting: left out keeps the type's own, empty is none.
        let mut settings = TableSettings::at([0.0, 0.0]);
        assert!(settings.has_title());
        settings.title = Some(String::new());
        assert!(!settings.has_title());
        settings.title = Some("PARTS".to_owned());
        assert!(settings.has_title());
    }

    /// A bill of materials of `rows` items, one name longer than the rest
    /// in its last row, so that its column's Auto width comes from a row
    /// of the last block.
    fn long_bom(rows: usize) -> TableData {
        TableData {
            title: "BILL OF MATERIALS".to_owned(),
            header: vec!["ITEM".to_owned(), "NAME".to_owned()],
            rows: (1..=rows)
                .map(|i| {
                    let name = if i == rows {
                        "A much longer component name".to_owned()
                    } else {
                        format!("Part {i}")
                    };
                    vec![i.to_string(), name]
                })
                .collect(),
            ..TableData::default()
        }
    }

    fn split(rows: u32, repeat_header: bool, side: SplitSide, gap: f64) -> Option<TableSplit> {
        Some(TableSplit {
            rows,
            repeat_header,
            side,
            gap,
        })
    }

    /// The closed rectangles of a laid table: one per block.
    fn frames(laid: &Laid) -> usize {
        laid.group
            .items
            .iter()
            .filter(|i| matches!(i, Item::Polyline { closed: true, .. }))
            .count()
    }

    fn count(laid: &Laid, text: &str) -> usize {
        placed(laid).iter().filter(|t| t.0 == text).count()
    }

    #[test]
    fn a_split_table_is_drawn_in_blocks_side_by_side() {
        // mitcad#5522: 30 rows split after 10, to the left without a gap.
        let place = [300.0, 280.0];
        let whole = long_bom(30);
        let one = table_edges(&whole, place, 1.0);
        let width = one.x[2] - one.x[0];
        let data = TableData {
            split: split(10, true, SplitSide::Left, 0.0),
            ..long_bom(30)
        };
        let blocks = table_block_edges(&data, place, 1.0);
        assert_eq!(blocks.len(), 3, "{blocks:?}");
        // The first block at the place, with the whole table's columns
        // (the long name of row 30 widens every block's NAME column).
        assert_eq!(blocks[0].x, one.x);
        assert_eq!(table_edges(&data, place, 1.0), blocks[0]);
        for (k, block) in blocks.iter().enumerate() {
            assert!((block.x[0] - (place[0] - k as f64 * width)).abs() < 1e-9);
            assert!(((block.x[2] - block.x[1]) - (one.x[2] - one.x[1])).abs() < 1e-9);
            // Hanging from the first block's top, a header and 10 rows.
            assert!((block.top - (place[1] - title_room(true, 1.0))).abs() < 1e-9);
            assert!(((block.top - block.bottom) - 11.0 * ROW).abs() < 1e-9);
        }
        // Sharing their border lines.
        assert!((blocks[1].x[2] - blocks[0].x[0]).abs() < 1e-9);
        let laid = lay_out_table(1, "parts-list", &data, place, 1.0);
        assert_eq!(frames(&laid), 3);
        assert_eq!(count(&laid, "ITEM"), 3);
        assert_eq!(count(&laid, "BILL OF MATERIALS"), 1);
        // Item 11 opens the second block, under its header, in its first
        // column; the title over the first block.
        let texts = placed(&laid);
        let eleven = texts.iter().find(|t| t.0 == "11").unwrap();
        assert!((eleven.1[0] - (blocks[1].x[0] + 1.5)).abs() < 1e-9);
        assert!((eleven.1[1] - texts.iter().find(|t| t.0 == "1").unwrap().1[1]).abs() < 1e-9);
        let title = texts.iter().find(|t| t.0 == "BILL OF MATERIALS").unwrap();
        assert!((title.1[0] - place[0]).abs() < 1e-9);
        // Every row once, in its order.
        for i in 1..=30 {
            assert_eq!(count(&laid, &i.to_string()), 1, "{i}");
        }

        // Right, 4 mm apart; 25 rows: the last block holds 5.
        let right = TableData {
            split: split(10, true, SplitSide::Right, 4.0),
            ..long_bom(25)
        };
        let blocks = table_block_edges(&right, place, 1.0);
        assert_eq!(blocks.len(), 3);
        assert!((blocks[1].x[0] - (blocks[0].x[2] + 4.0)).abs() < 1e-9);
        assert!((blocks[2].x[0] - (blocks[1].x[2] + 4.0)).abs() < 1e-9);
        assert!(((blocks[2].top - blocks[2].bottom) - 6.0 * ROW).abs() < 1e-9);

        // Repeat Header off: the header in the first block only, the
        // others' first row at the same top.
        let bare = TableData {
            split: split(10, false, SplitSide::Left, 0.0),
            ..long_bom(30)
        };
        let blocks = table_block_edges(&bare, place, 1.0);
        let laid = lay_out_table(1, "parts-list", &bare, place, 1.0);
        assert_eq!(count(&laid, "ITEM"), 1);
        assert_eq!(frames(&laid), 3);
        assert!((blocks[1].top - blocks[0].top).abs() < 1e-9);
        assert!(((blocks[1].top - blocks[1].bottom) - 10.0 * ROW).abs() < 1e-9);
        let eleven = placed(&laid).into_iter().find(|t| t.0 == "11").unwrap();
        let header = placed(&laid).into_iter().find(|t| t.0 == "ITEM").unwrap();
        assert!((eleven.1[1] - header.1[1]).abs() < 1e-9);

        // Header Row Bottom: every block stands on the first one's bottom
        // line, its header the lowest row.
        let low = TableData {
            header_row: HeaderRow::Bottom,
            split: split(10, true, SplitSide::Left, 0.0),
            ..long_bom(25)
        };
        let blocks = table_block_edges(&low, [300.0, 20.0], 1.0);
        for block in &blocks {
            assert!((block.bottom - 20.0).abs() < 1e-9, "{block:?}");
        }
        assert!(((blocks[2].top - blocks[2].bottom) - 6.0 * ROW).abs() < 1e-9);
        let laid = lay_out_table(1, "parts-list", &low, [300.0, 20.0], 1.0);
        let texts = placed(&laid);
        let headers: Vec<_> = texts.iter().filter(|t| t.0 == "ITEM").collect();
        assert_eq!(headers.len(), 3);
        assert!(
            headers
                .iter()
                .all(|h| (h.1[1] - headers[0].1[1]).abs() < 1e-9)
        );
        let title = texts.iter().find(|t| t.0 == "BILL OF MATERIALS").unwrap();
        assert!(title.1[1] > blocks[0].top && (title.1[0] - 300.0).abs() < 1e-9);

        // Rows that fit in one block, or no split: drawn as before.
        let plain = lay_out_table(1, "parts-list", &whole, place, 1.0);
        for rows in [30, 31, 1000] {
            let fits = TableData {
                split: split(rows, false, SplitSide::Right, 9.0),
                ..long_bom(30)
            };
            let laid = lay_out_table(1, "parts-list", &fits, place, 1.0);
            assert_eq!(laid.group.items, plain.group.items, "{rows}");
            assert_eq!(table_block_edges(&fits, place, 1.0), vec![one.clone()]);
        }
    }

    #[test]
    fn a_split_is_checked_for_every_table_and_saved_only_when_set() {
        let mut settings = TableSettings::at([0.0, 0.0]);
        assert!(settings.split().is_none() && settings.repeat_header);
        let text = serde_json::to_string(&settings).unwrap();
        for key in ["split_rows", "repeat_header", "split_side", "split_gap"] {
            assert!(!text.contains(key), "{text}");
        }
        let old: TableSettings = serde_json::from_str(r#"{"place": [1, 2]}"#).unwrap();
        assert_eq!(old.split_rows, None);
        assert!(old.repeat_header && old.split_side == SplitSide::Left && old.split_gap == 0.0);

        settings.split_rows = Some(50);
        settings.repeat_header = false;
        settings.split_side = SplitSide::Right;
        settings.split_gap = 2.5;
        settings.check(true).unwrap();
        settings.check(false).unwrap();
        settings.check_bends().unwrap();
        assert_eq!(
            settings.split(),
            split(50, false, SplitSide::Right, 2.5),
            "{settings:?}"
        );
        let text = serde_json::to_string(&settings).unwrap();
        assert!(
            text.contains(r#""split_rows":50"#)
                && text.contains(r#""repeat_header":false"#)
                && text.contains(r#""split_side":"right""#)
                && text.contains(r#""split_gap":2.5"#),
            "{text}"
        );
        assert_eq!(
            serde_json::from_str::<TableSettings>(&text).unwrap(),
            settings
        );
        // The settings carried into the table's data.
        let data = TableData::default().formatted(Some(&settings), &[]);
        assert_eq!(data.split, settings.split());

        settings.split_rows = Some(0);
        for result in [
            settings.check(true),
            settings.check(false),
            settings.check_bends(),
        ] {
            assert!(result.unwrap_err().contains("one row at least"));
        }
        settings.split_rows = Some(10);
        for gap in [-1.0, f64::NAN, f64::INFINITY, TABLE_LENGTH_MAX + 1.0] {
            settings.split_gap = gap;
            assert!(settings.check(false).unwrap_err().contains("gap"), "{gap}");
        }
        settings.split_gap = TABLE_LENGTH_MAX;
        settings.check(false).unwrap();
    }
}
