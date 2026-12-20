// SPDX-License-Identifier: MIT
//! Plot style tables (mitcad#4749): what a plot changes of an object's
//! color and line weight. A color-dependent table (`.ctb`) has a style for
//! each of the 255 indexed colors, chosen by the object's color; a named
//! table (`.stb`) has styles by name, `Normal` first, chosen by the
//! object's plot style name (DXF 390, by layer through its layer's).
//!
//! The files are read from the format's published facts alone: a first
//! line naming the format and its compression (`PIAFILEVERSION_2.0,…,
//! compress`), `pmzlibcodec`, three little-endian 32-bit numbers (a check
//! sum, the text's length and the compressed length) and a zlib stream of
//! the table's text; the text is `key=value` lines and `name{ … }` blocks:
//! `aci_table_available` (a color-dependent table), `plot_style{` with a
//! block for each style (`name`, `description`, `color`, `color_policy`,
//! `screen`, `linetype`, `lineweight`, …) and `custom_lineweight_table{`
//! (the line weights a style's `lineweight` indexes, millimeters, whatever
//! `custom_lineweight_display_units` shows them in). A text value starts
//! with a quote that is not closed. No other program's reader was used;
//! the reader was checked against the tables another program installs
//! (mitcad#5035), whose shape `table_tests.rs` copies in tables of its own.

use encoding_rs::WINDOWS_1252;
use serde::{Deserialize, Serialize};

use crate::entity::{is_default, is_true, yes};

/// What a plot style table's styles are chosen by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableKind {
    /// Color-dependent (`.ctb`): a style for each indexed color, 1 to 255.
    Color,
    /// Named (`.stb`): styles by name, `Normal` first.
    Named,
}

/// The name of a named table's first style, which keeps an object as it
/// is, and the style of an object without a plot style name of its own.
pub const NORMAL: &str = "Normal";

/// The plot style tables MitCad has of its own, by file name.
pub const BUILTIN_TABLES: [&str; 2] = ["monochrome.ctb", "grayscale.ctb"];

/// The line weights a style's `lineweight` indexes when a file gives no
/// table of its own, millimeters; the first, 0, is the object's own.
pub const DEFAULT_LINEWEIGHTS: [f64; 27] = [
    0.0, 0.05, 0.09, 0.10, 0.13, 0.15, 0.18, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50, 0.53, 0.60,
    0.65, 0.70, 0.80, 0.90, 1.00, 1.06, 1.20, 1.40, 1.58, 2.00, 2.11,
];

/// A table's line type number that keeps the object's line type.
const OBJECT_LINETYPE: u8 = 31;

/// A style's color that keeps the object's own beside -1: the indexed
/// color mode's marker (0xC3 in the top byte) with white's bytes.
const OBJECT_COLOR_INDEXED: u32 = 0xC3FF_FFFF;

fn full() -> u8 {
    100
}

fn is_full(v: &u8) -> bool {
    *v == 100
}

/// How a style ends its open lines (a file's `end_style`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEnd {
    Butt,
    Square,
    Round,
    Diamond,
    /// The object's own.
    #[default]
    Object,
}

impl LineEnd {
    /// Its number in a file.
    pub fn code(self) -> i64 {
        match self {
            LineEnd::Butt => 0,
            LineEnd::Square => 1,
            LineEnd::Round => 2,
            LineEnd::Diamond => 3,
            LineEnd::Object => 4,
        }
    }

    /// The end style of a file's number; the object's own for another.
    pub fn from_code(code: i64) -> LineEnd {
        match code {
            0 => LineEnd::Butt,
            1 => LineEnd::Square,
            2 => LineEnd::Round,
            3 => LineEnd::Diamond,
            _ => LineEnd::Object,
        }
    }
}

/// How a style joins its lines' segments (a file's `join_style`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineJoin {
    Miter,
    Bevel,
    Round,
    Diamond,
    /// The object's own.
    #[default]
    Object,
}

impl LineJoin {
    /// Its number in a file.
    pub fn code(self) -> i64 {
        match self {
            LineJoin::Miter => 0,
            LineJoin::Bevel => 1,
            LineJoin::Round => 2,
            LineJoin::Diamond => 3,
            LineJoin::Object => 5,
        }
    }

    /// The join style of a file's number; the object's own for another.
    pub fn from_code(code: i64) -> LineJoin {
        match code {
            0 => LineJoin::Miter,
            1 => LineJoin::Bevel,
            2 => LineJoin::Round,
            3 => LineJoin::Diamond,
            _ => LineJoin::Object,
        }
    }
}

/// How a style fills its filled areas (a file's `fill_style`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillStyle {
    Solid,
    Checkerboard,
    Crosshatch,
    Diamonds,
    HorizontalBars,
    SlantLeft,
    SlantRight,
    SquareDots,
    VerticalBars,
    /// The object's own.
    #[default]
    Object,
}

/// The fill styles in the order of their numbers in a file, from 64.
const FILL_STYLES: [FillStyle; 10] = [
    FillStyle::Solid,
    FillStyle::Checkerboard,
    FillStyle::Crosshatch,
    FillStyle::Diamonds,
    FillStyle::HorizontalBars,
    FillStyle::SlantLeft,
    FillStyle::SlantRight,
    FillStyle::SquareDots,
    FillStyle::VerticalBars,
    FillStyle::Object,
];

impl FillStyle {
    /// Its number in a file (64 to 73).
    pub fn code(self) -> i64 {
        let at = FILL_STYLES.iter().position(|f| *f == self).unwrap_or(9);
        64 + at as i64
    }

    /// The fill style of a file's number; the object's own for another.
    pub fn from_code(code: i64) -> FillStyle {
        usize::try_from(code - 64)
            .ok()
            .and_then(|i| FILL_STYLES.get(i).copied())
            .unwrap_or(FillStyle::Object)
    }
}

/// What one plot style changes of an object plotted with it; None keeps
/// the object's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlotStyle {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The color it plots in, red, green and blue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Plotted in a gray of the color's lightness.
    #[serde(default, skip_serializing_if = "is_default")]
    pub grayscale: bool,
    /// The ink's intensity, percent: 100 full, 0 none (white paper).
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub screening: u8,
    /// The line weight it plots with, millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineweight: Option<f64>,
    /// A fixed line type of the table (0 to 30, [`fixed_linetype`]) the
    /// style plots its objects with; None or 31 and above: the object's
    /// own line type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linetype: Option<u8>,
    /// A color the device lacks made of dots of the ones it has
    /// (mitcad#5225; a file's `color_policy` bit 1).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub dither: bool,
    /// The pen of a pen plotter, 1 to 32; 0 automatic.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pen: u8,
    /// The virtual pen of a device without pens, 1 to 255; 0 automatic.
    #[serde(default, skip_serializing_if = "is_default")]
    pub virtual_pen: u8,
    /// A fixed line type's pattern fitted to the line, so that it ends in
    /// a whole dash (`adaptive_linetype`).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub adaptive: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub line_end: LineEnd,
    #[serde(default, skip_serializing_if = "is_default")]
    pub line_join: LineJoin,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill: FillStyle,
}

/// The dash patterns of a plot style's fixed line types (0 to 30; 31
/// and above plot the object's own), in multiples of the line's width as
/// ISO 128 measures its line types: a positive length a dash, a negative
/// one a gap, 0 a dot. 0 is solid (no pattern). 17 to 30 are ISO 128's
/// types 02 to 15; 1 to 16 the same elements in the other common
/// combinations their names give (dashed, dotted, dash dot, short, medium
/// and long dashes, doubled dashes, a sparse dot).
const FIXED_LINETYPES: [&[f64]; 31] = [
    &[],
    &[18.0, -6.0],
    &[0.0, -3.0],
    &[12.0, -3.0, 0.0, -3.0],
    &[6.0, -3.0],
    &[12.0, -3.0],
    &[24.0, -3.0],
    &[6.0, -3.0, 6.0, -6.0],
    &[12.0, -3.0, 12.0, -6.0],
    &[24.0, -3.0, 24.0, -6.0],
    &[12.0, -3.0, 24.0, -3.0],
    &[12.0, -3.0, 6.0, -3.0, 6.0, -3.0],
    &[24.0, -3.0, 6.0, -3.0],
    &[24.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    &[24.0, -3.0, 0.0, -3.0],
    &[12.0, -3.0, 0.0, -3.0, 6.0, -3.0, 0.0, -3.0],
    &[0.0, -12.0],
    &[12.0, -3.0],
    &[12.0, -18.0],
    &[24.0, -3.0, 0.0, -3.0],
    &[24.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    &[24.0, -3.0, 0.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    &[0.0, -3.0],
    &[24.0, -3.0, 6.0, -3.0],
    &[24.0, -3.0, 6.0, -3.0, 6.0, -3.0],
    &[12.0, -3.0, 0.0, -3.0],
    &[12.0, -3.0, 12.0, -3.0, 0.0, -3.0],
    &[12.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    &[12.0, -3.0, 12.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    &[12.0, -3.0, 0.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    &[12.0, -3.0, 12.0, -3.0, 0.0, -3.0, 0.0, -3.0, 0.0, -3.0],
];

/// A fixed line type's dash pattern ([`FIXED_LINETYPES`], in line
/// widths); None for 31 and above (the object's own line type).
pub fn fixed_linetype(n: u8) -> Option<&'static [f64]> {
    FIXED_LINETYPES.get(usize::from(n)).copied()
}

impl PlotStyle {
    /// A style that keeps an object as it is.
    pub fn object(name: impl Into<String>) -> PlotStyle {
        PlotStyle {
            name: name.into(),
            description: String::new(),
            color: None,
            grayscale: false,
            screening: 100,
            lineweight: None,
            linetype: None,
            dither: true,
            pen: 0,
            virtual_pen: 0,
            adaptive: true,
            line_end: LineEnd::Object,
            line_join: LineJoin::Object,
            fill: FillStyle::Object,
        }
    }

    /// The color an object of `color` (None: the ink, black on paper)
    /// plots in with this style.
    pub fn color_of(&self, color: Option<[u8; 3]>) -> Option<[u8; 3]> {
        let mut out = self.color.or(color);
        if self.grayscale {
            out = Some(gray(out.unwrap_or([0, 0, 0])));
        }
        if self.screening < 100 {
            out = Some(screened(out.unwrap_or([0, 0, 0]), self.screening));
        }
        out
    }
}

/// A color's gray of the same lightness (ITU-R BT.601's weights).
pub fn gray([r, g, b]: [u8; 3]) -> [u8; 3] {
    let v = 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
    let v = v.round().clamp(0.0, 255.0) as u8;
    [v, v, v]
}

/// A color at `percent` of its intensity on white paper.
pub fn screened(c: [u8; 3], percent: u8) -> [u8; 3] {
    let k = f64::from(percent.min(100)) / 100.0;
    c.map(|v| {
        let v = 255.0 - (255.0 - f64::from(v)) * k;
        v.round().clamp(0.0, 255.0) as u8
    })
}

/// A plot style table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlotStyleTable {
    /// Its file name (`monochrome.ctb`): what a sheet's plot settings name.
    pub name: String,
    pub kind: TableKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// A color-dependent table's 255 styles in the order of the colors; a
    /// named table's in its order.
    pub styles: Vec<PlotStyle>,
}

impl PlotStyleTable {
    /// A color-dependent table whose every color plots as `style` makes
    /// it, `Color_1` to `Color_255`.
    fn each_color(name: &str, description: &str, style: impl Fn(&str) -> PlotStyle) -> Self {
        PlotStyleTable {
            name: name.to_string(),
            kind: TableKind::Color,
            description: description.to_string(),
            styles: (1..=255).map(|i| style(&format!("Color_{i}"))).collect(),
        }
    }

    /// MitCad's own table: every color black, the objects' line weights.
    pub fn monochrome() -> Self {
        Self::each_color("monochrome.ctb", "Every color black", |name| PlotStyle {
            color: Some([0, 0, 0]),
            ..PlotStyle::object(name)
        })
    }

    /// MitCad's own table: every color in its gray.
    pub fn grayscale() -> Self {
        Self::each_color("grayscale.ctb", "Every color in its gray", |name| {
            PlotStyle {
                grayscale: true,
                ..PlotStyle::object(name)
            }
        })
    }

    /// One of MitCad's own tables by file name (any case).
    pub fn builtin(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "monochrome.ctb" => Some(Self::monochrome()),
            "grayscale.ctb" => Some(Self::grayscale()),
            _ => None,
        }
    }

    /// A color-dependent table's style of an indexed color (1 to 255).
    pub fn by_index(&self, index: u8) -> Option<&PlotStyle> {
        if self.kind != TableKind::Color || index == 0 {
            return None;
        }
        self.styles.get(usize::from(index) - 1)
    }

    /// A named table's style by name (any case).
    pub fn by_name(&self, name: &str) -> Option<&PlotStyle> {
        if self.kind != TableKind::Named {
            return None;
        }
        self.styles
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
    }
}

// --- The files ---------------------------------------------------------------------

/// The marker after which a compressed file's lengths and stream follow.
const CODEC: &[u8] = b"pmzlibcodec";

/// A part of a table's text: its values and its blocks, in order.
#[derive(Debug, Default)]
struct Node {
    values: Vec<(String, String)>,
    blocks: Vec<(String, Node)>,
}

impl Node {
    fn value(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    fn block(&self, key: &str) -> Option<&Node> {
        self.blocks
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, n)| n)
    }
}

/// A value as the text has it: a text's opening quote (and a closing one,
/// if any) taken off.
fn unquoted(v: &str) -> String {
    let v = v.trim();
    let v = v.strip_prefix('"').unwrap_or(v);
    let v = v.strip_suffix('"').unwrap_or(v);
    v.to_string()
}

/// The text of a table as blocks of values.
fn parse_text(text: &str) -> Result<Node, String> {
    let mut stack: Vec<(String, Node)> = vec![(String::new(), Node::default())];
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        // A value is looked for before a block: a block's name has no `=`,
        // and a text value may end in a brace (`description="a{`).
        if line == "}" {
            if stack.len() < 2 {
                return Err(format!("line {} closes a block that was not opened", i + 1));
            }
            let (key, node) = stack.pop().expect("two or more");
            stack
                .last_mut()
                .expect("one left")
                .1
                .blocks
                .push((key, node));
        } else if let Some((key, value)) = line.split_once('=') {
            stack
                .last_mut()
                .expect("the top")
                .1
                .values
                .push((key.trim().to_string(), unquoted(value)));
        } else if let Some(key) = line.strip_suffix('{') {
            stack.push((key.trim().to_string(), Node::default()));
        } else {
            return Err(format!("line {} is no “key=value” line", i + 1));
        }
    }
    if stack.len() != 1 {
        return Err("a block of the table is not closed".to_string());
    }
    Ok(stack.pop().expect("the top").1)
}

/// The table's text from a file's bytes: inflated after its header, or
/// the bytes themselves when they are the text already.
fn table_text(bytes: &[u8]) -> Result<String, String> {
    if !bytes.starts_with(b"PIAFILEVERSION") {
        return String::from_utf8(bytes.to_vec())
            .map_err(|_| "the file is no plot style table".to_string());
    }
    let header_end = bytes
        .iter()
        .position(|b| *b == b'\n')
        .ok_or("the file's first line does not end")?;
    let header = String::from_utf8_lossy(&bytes[..header_end]);
    if !header.contains("compress") {
        return String::from_utf8(bytes[header_end + 1..].to_vec())
            .map_err(|_| "the file's table is not text".to_string());
    }
    let at = bytes
        .windows(CODEC.len())
        .position(|w| w == CODEC)
        .ok_or("the file names no compression it can be read with")?;
    let lengths = at + CODEC.len();
    let stream = lengths + 12;
    if bytes.len() <= stream {
        return Err("the file ends before its table".to_string());
    }
    let word = |k: usize| {
        let b = &bytes[lengths + 4 * k..lengths + 4 * k + 4];
        u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize
    };
    let (inflated_len, compressed_len) = (word(1), word(2));
    let end = (stream + compressed_len).min(bytes.len());
    let data = &bytes[stream..if compressed_len > 0 { end } else { bytes.len() }];
    let inflated = miniz_oxide::inflate::decompress_to_vec_zlib(data)
        .map_err(|_| "the file's table cannot be inflated: it is damaged".to_string())?;
    if inflated_len != 0 && inflated.len() != inflated_len {
        return Err(format!(
            "the file's table is {} bytes long where its header says {inflated_len}",
            inflated.len()
        ));
    }
    // The text is in the Windows Latin code page.
    let (text, _) = WINDOWS_1252.decode_without_bom_handling(&inflated);
    Ok(text.into_owned())
}

/// A style's color: -1 and [`OBJECT_COLOR_INDEXED`] the object's own,
/// any other the red, green and blue of its low three bytes, whatever its
/// top byte says of how it was chosen (0xFF or 0xC2 a true color, 0xC3 an
/// indexed one: black chosen by index is 0xC3000000).
fn style_color(value: Option<&str>) -> Option<[u8; 3]> {
    let v: i64 = value?.trim().parse().ok()?;
    let v = v as u32;
    if v == u32::MAX || v == OBJECT_COLOR_INDEXED {
        return None;
    }
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Reads a plot style table file (`.ctb` or `.stb`) named `name`, or says
/// in words why it cannot.
pub fn read_table(bytes: &[u8], name: &str) -> Result<PlotStyleTable, String> {
    let text = table_text(bytes)?;
    let root = parse_text(&text)?;
    let lower = name.to_ascii_lowercase();
    let kind = match root.value("aci_table_available") {
        Some(v) if v.trim().eq_ignore_ascii_case("TRUE") => TableKind::Color,
        Some(_) => TableKind::Named,
        None if lower.ends_with(".stb") => TableKind::Named,
        None => TableKind::Color,
    };
    let weights: Vec<f64> = match root.block("custom_lineweight_table") {
        Some(table) => {
            let mut w: Vec<(usize, f64)> = table
                .values
                .iter()
                .filter_map(|(k, v)| Some((k.trim().parse().ok()?, v.trim().parse().ok()?)))
                .collect();
            w.sort_by_key(|(k, _)| *k);
            w.into_iter().map(|(_, v)| v).collect()
        }
        None => DEFAULT_LINEWEIGHTS.to_vec(),
    };
    let Some(styles_block) = root.block("plot_style") else {
        return Err("the file has no plot styles".to_string());
    };
    let mut numbered: Vec<(usize, PlotStyle)> = Vec::new();
    for (k, (key, s)) in styles_block.blocks.iter().enumerate() {
        let order = key.trim().parse().unwrap_or(k);
        let name = s
            .value("name")
            .map(str::to_string)
            .unwrap_or_else(|| format!("Style_{}", order + 1));
        let int = |key: &str| s.value(key).and_then(|v| v.trim().parse::<i64>().ok());
        let lineweight = int("lineweight")
            .and_then(|i| usize::try_from(i).ok())
            .filter(|i| *i > 0)
            .and_then(|i| weights.get(i).copied())
            .filter(|w| w.is_finite() && *w > 0.0);
        let linetype = int("linetype")
            .and_then(|v| u8::try_from(v).ok())
            .filter(|v| *v != OBJECT_LINETYPE);
        let policy = int("color_policy");
        let flag = |key: &str| {
            s.value(key)
                .is_none_or(|v| !v.trim().eq_ignore_ascii_case("FALSE"))
        };
        let pen = |key: &str, top: i64| int(key).map_or(0, |v| v.clamp(0, top) as u8);
        // A style's end, join and fill numbers; -1 (the object's own) for
        // none.
        let code = |key: &str| int(key).unwrap_or(-1);
        numbered.push((
            order,
            PlotStyle {
                name,
                description: s.value("description").unwrap_or_default().to_string(),
                color: style_color(s.value("color")),
                grayscale: policy.is_some_and(|p| p & 2 != 0),
                screening: int("screen").map_or(100, |v| v.clamp(0, 100) as u8),
                lineweight,
                linetype,
                dither: policy.is_none_or(|p| p & 1 != 0),
                pen: pen("physical_pen_number", 32),
                virtual_pen: pen("virtual_pen_number", 255),
                adaptive: flag("adaptive_linetype"),
                line_end: LineEnd::from_code(code("end_style")),
                line_join: LineJoin::from_code(code("join_style")),
                fill: FillStyle::from_code(code("fill_style")),
            },
        ));
    }
    numbered.sort_by_key(|(k, _)| *k);
    let mut styles: Vec<PlotStyle> = numbered.into_iter().map(|(_, s)| s).collect();
    if kind == TableKind::Color {
        if styles.len() < 255 {
            for i in styles.len() + 1..=255 {
                styles.push(PlotStyle::object(format!("Color_{i}")));
            }
        }
        styles.truncate(255);
    } else if !styles.iter().any(|s| s.name.eq_ignore_ascii_case(NORMAL)) {
        styles.insert(0, PlotStyle::object(NORMAL));
    }
    Ok(PlotStyleTable {
        name: name.to_string(),
        kind,
        description: root.value("description").unwrap_or_default().to_string(),
        styles,
    })
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
