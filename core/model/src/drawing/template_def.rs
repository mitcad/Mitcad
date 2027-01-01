// SPDX-License-Identifier: MIT
//! Sheet templates and revisions as a design keeps them (mitcad#707 phase
//! 4): a template's frame, title block, fields and revision table, a
//! drawing's revisions, with their checks and the names a template's fields
//! fill in. A sheet keeps a complete copy of its template. The templates'
//! libraries, the built-in ones and their drawing on a sheet are the
//! drawing crate's (`mitcad-model-drawing`, its `template`), above the
//! model (mitcad#777).
//!
//! A title block may hold images (a company's logo, mitcad#1625): PNG,
//! JPEG or SVG files kept in the template as base64, so that a sheet's
//! copy of its template carries them.
//!
//! A template may leave out its frame or its title block (mitcad#2325:
//! `show_frame`, `show_title_block`, both true when left out); the
//! built-in Blank has neither, its views using the whole sheet within its
//! margins.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::annotate_def::{
    AnnotationColor, AnnotationType, PenPattern, PenWidth, SketchPen, check_height,
};
use super::tables_def::TableSettings;
use super::text_style::TextStyle;
use super::zones::ZONE_MARGIN;
use super::{Orientation, P2, Projection, SheetSize, Standard};
use crate::appearance::ImageData;

/// The `format` of a template's file.
pub const TEMPLATE_FORMAT: &str = "mitcad-drawing-template";
/// A revision table's rows, mm.
#[doc(hidden)]
pub const REVISION_ROW: f64 = 5.0;

fn default_margins() -> [f64; 4] {
    [20.0, 10.0, 10.0, 10.0]
}

fn default_rows() -> usize {
    4
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_off(value: &bool) -> bool {
    !*value
}

/// A sheet template: its frame, title block and revision table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetTemplate {
    /// [`TEMPLATE_FORMAT`] in a library's file; left out in a sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Unique in its library: its file's name without `.json`.
    pub id: String,
    pub name: String,
    /// Where it came from: `builtin`, `user` or `project` (given when it
    /// is read, left out of a library's file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// The sheet size a drawing made with it starts with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<SheetSize>,
    /// The projection method a drawing made with it starts with (ISO: first
    /// angle, ANSI: third angle; mitcad#725).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<Projection>,
    /// The dimensioning standard a drawing made with it starts with (ISO:
    /// `iso`, ANSI: `asme`; mitcad#2047).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard: Option<Standard>,
    /// The New Dimension Color a drawing made with it starts with
    /// (mitcad#6704), as Save as Template… keeps it from the drawing. Left
    /// out while there is none (the built-in and imported templates), so
    /// that older templates read and write as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimension_color: Option<AnnotationColor>,
    /// The frame's distances from the sheet's edges: left, bottom, right,
    /// top, mm (ISO 5457: 20 on the left for filing, 10 elsewhere).
    #[serde(default = "default_margins")]
    pub margins: [f64; 4],
    /// Its title block's layout, given by every template (one without it
    /// is no template); a template that draws none (`show_title_block`
    /// false) keeps it for when the title block editor puts the block
    /// back (Blank: an empty 180 x 36 mm block).
    pub title_block: BlockLayout,
    /// A revision table above the title block or in the frame's upper right
    /// corner (its `place`, mitcad#6259), drawn once the drawing has a
    /// revision; its columns' headings and widths its own or MitCad's
    /// (mitcad#5159).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_table: Option<RevisionLayout>,
    /// Whether it draws its frame (mitcad#2325; true when left out, as in
    /// every template before): false leaves the frame's outline out, its
    /// margins still bounding the views' area.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_frame: bool,
    /// Whether its frame is marked with zones (mitcad#6959): letters and
    /// numbers along its edges that name the fields of the sheet
    /// ([`super::zones::ZoneGrid`]). Off when left out, as in every
    /// template before, and written only while it is on; it does nothing
    /// without the frame ([`Self::zones_shown`]).
    #[serde(default, skip_serializing_if = "is_off")]
    pub zones: bool,
    /// Whether it draws its title block (mitcad#2325; true when left out):
    /// false leaves out the block, its fields and the revision table, and
    /// the views' area reaches down to the frame's bottom. (The key
    /// `title_block` is the block's layout, kept for when the block is
    /// put back.)
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_title_block: bool,
    /// Its own named properties with their defaults (mitcad#4505:
    /// `Checked By`, `Customer`): a field's `{Checked By}` shows the
    /// sheet's value (Sheet…, the sheet's `title_block.properties`), else
    /// the default here, else the component's property of that name.
    /// Left out while there are none, so that older templates read and
    /// write as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<TemplateProperty>,
    /// The format a new table of each kind starts with on its sheets
    /// (mitcad#5676: a Bill of Materials', a Hole Table's, a Bend
    /// Table's), as Save Format to Template kept it from a table. Left
    /// out while there are none, so that older templates read and write
    /// as before.
    #[serde(default, skip_serializing_if = "TableFormats::is_empty")]
    pub table_formats: TableFormats,
}

/// A template's own property (mitcad#4505): its name, as a field's braces
/// write it, and the value it shows while a sheet gives it none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateProperty {
    pub name: String,
    /// Empty: the component's property of that name, as without the
    /// declaration.
    #[serde(default, rename = "default", skip_serializing_if = "String::is_empty")]
    pub default_value: String,
}

/// The names a title block's field fills in by itself (mitcad#4505: the
/// user guide's table and the title block editor's Insert Property…), in
/// the order the list shows them; besides them `param:Name`, a template's
/// own properties and any property of the component. A property may have the
/// name of one of [`SHEET_COMPONENT_NAMES`], kept from before it was here.
/// `model-api/src/drawing_templates.rs` works their values out.
pub const TITLE_NAMES: [&str; 21] = [
    "title",
    "name",
    "drawing",
    "number",
    "part_number",
    "part_name",
    "sheet_part_number",
    "description",
    "author",
    "date",
    "scale",
    "sheet",
    "sheet_number",
    "sheets",
    "size",
    "units",
    "projection",
    "revision",
    "release",
    "material",
    "mass",
];

/// How a field's label and value sit across its cell (mitcad#4505).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldAlign {
    /// From the cell's left edge, as every field before.
    #[default]
    Left,
    /// In the cell's middle.
    Center,
    /// To the cell's right edge.
    Right,
}

impl FieldAlign {
    pub fn is_left(&self) -> bool {
        *self == Self::Left
    }
}

/// A title block in the frame's lower right corner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockLayout {
    /// mm.
    pub width: f64,
    pub height: f64,
    /// Lines in it, `[x0, y0, x1, y1]` in mm from its lower left corner,
    /// thin and continuous; or, with a Width, Pattern or Pattern Scale of
    /// its own (mitcad#6007), `{"points": [x0, y0, x1, y1], "width":
    /// "thick", "pattern": "dashed", "pattern_scale": 2}` ([`BlockLine`]).
    /// Its outline is drawn wide.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<BlockLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<TemplateField>,
    /// Where the projection symbol starts (its left end, on its axis), mm
    /// from the block's lower left corner; no symbol when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection_symbol: Option<P2>,
    /// Images in it, such as a logo (mitcad#1625), drawn under its lines
    /// and texts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<BlockImage>,
}

/// The largest Pattern Scale of a title block's line (mitcad#6007).
pub const MAX_PATTERN_SCALE: f64 = 100.0;

/// A line of a title block (mitcad#6007): its ends, mm from the block's
/// lower left corner, its Width and Pattern (as a line drawn on a sheet
/// takes them) and its Pattern Scale, which multiplies the pattern's
/// dashes and gaps (1: as the pen's own). A thin continuous line of scale
/// 1, every line before, reads and writes as its four numbers alone
/// (`[x0, y0, x1, y1]`); any other as an object with `points` and what it
/// has of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockLine {
    pub points: [f64; 4],
    pub width: PenWidth,
    pub pattern: PenPattern,
    pub pattern_scale: f64,
}

impl BlockLine {
    /// A thin continuous line, as every line before mitcad#6007.
    pub const fn plain(points: [f64; 4]) -> Self {
        Self {
            points,
            width: PenWidth::Thin,
            pattern: PenPattern::Continuous,
            pattern_scale: 1.0,
        }
    }

    /// Its pen: its Width with its Pattern.
    pub fn pen(&self) -> SketchPen {
        SketchPen::new(self.width, self.pattern)
    }

    /// Whether it is thin, continuous and of scale 1, written as its four
    /// numbers.
    pub fn is_plain(&self) -> bool {
        self.width == PenWidth::Thin
            && self.pattern == PenPattern::Continuous
            && self.pattern_scale == 1.0
    }

    /// Whether its ends are points.
    pub fn finite(&self) -> bool {
        self.points.iter().all(|v| v.is_finite())
    }

    /// Whether its Pattern Scale is more than 0 and at most
    /// [`MAX_PATTERN_SCALE`].
    pub fn scale_valid(&self) -> bool {
        self.pattern_scale.is_finite()
            && self.pattern_scale > 0.0
            && self.pattern_scale <= MAX_PATTERN_SCALE
    }
}

impl From<[f64; 4]> for BlockLine {
    fn from(points: [f64; 4]) -> Self {
        Self::plain(points)
    }
}

fn is_thin(width: &PenWidth) -> bool {
    *width == PenWidth::Thin
}

fn is_continuous(pattern: &PenPattern) -> bool {
    *pattern == PenPattern::Continuous
}

fn is_one(scale: &f64) -> bool {
    *scale == 1.0
}

fn one() -> f64 {
    1.0
}

/// A [`BlockLine`] as an object, as written when it is not plain.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StyledLine {
    points: [f64; 4],
    #[serde(default, skip_serializing_if = "is_thin")]
    width: PenWidth,
    #[serde(default, skip_serializing_if = "is_continuous")]
    pattern: PenPattern,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pattern_scale: f64,
}

impl Serialize for BlockLine {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_plain() {
            return self.points.serialize(serializer);
        }
        StyledLine {
            points: self.points,
            width: self.width,
            pattern: self.pattern,
            pattern_scale: self.pattern_scale,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for BlockLine {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(deserializer)?;
        if value.is_array() {
            let points: [f64; 4] = serde_json::from_value(value).map_err(|e| {
                D::Error::custom(format!("a title block's line is four numbers: {e}"))
            })?;
            return Ok(Self::plain(points));
        }
        let styled: StyledLine = serde_json::from_value(value)
            .map_err(|e| D::Error::custom(format!("a title block's line: {e}")))?;
        Ok(Self {
            points: styled.points,
            width: styled.width,
            pattern: styled.pattern,
            pattern_scale: styled.pattern_scale,
        })
    }
}

/// The largest image a title block holds (decoded), 4 MB.
pub const MAX_BLOCK_IMAGE: usize = 4 << 20;

/// An image of a title block (mitcad#1625).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockImage {
    /// Its box's lower left corner, mm from the block's lower left corner.
    pub at: P2,
    /// Its box's width and height, mm: the image is drawn whole in its
    /// middle, its proportions kept ([`fitted_box`]).
    pub size: P2,
    /// The file's bytes, base64: a PNG, JPEG or SVG image.
    pub data: ImageData,
}

/// What an image of a title block is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Svg,
}

impl ImageKind {
    /// `png`, `jpeg`, `svg`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Svg => "svg",
        }
    }

    /// Its media type, as a data URL names it.
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Svg => "image/svg+xml",
        }
    }
}

/// What a file's bytes are, if they are a PNG, JPEG or SVG image: by the
/// PNG's and the JPEG's signatures, an SVG's root element.
pub fn image_kind(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(ImageKind::Png);
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(ImageKind::Jpeg);
    }
    svg_root(bytes).map(|_| ImageKind::Svg)
}

/// The start tag of an SVG file's root element (`<svg …>`), within its
/// first 4 kB after an XML declaration, comments and a doctype.
fn svg_root(bytes: &[u8]) -> Option<&str> {
    let head = &bytes[..bytes.len().min(4096)];
    let text = match std::str::from_utf8(head) {
        Ok(text) => text,
        // Cut inside a character: the valid part.
        Err(e) => std::str::from_utf8(&head[..e.valid_up_to()]).ok()?,
    };
    let start = text.find("<svg")?;
    let after = text[start + 4..].chars().next()?;
    if !(after.is_whitespace() || after == '>' || after == '/') {
        return None;
    }
    let end = text[start..].find('>')?;
    Some(&text[start..start + end + 1])
}

/// The value of an attribute in a start tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().last();
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            continue;
        }
        let inner = &value[1..];
        return inner.find(quote).map(|end| &inner[..end]);
    }
    None
}

/// A length of an SVG's `width` or `height` without its unit (`120`,
/// `30mm`), not a percentage.
fn svg_length(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.ends_with('%') {
        return None;
    }
    let number: String = text
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
        .collect();
    number
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v > 0.0)
}

/// An image's width per height ([`image_size`]).
pub fn image_aspect(bytes: &[u8], kind: ImageKind) -> Option<f64> {
    image_size(bytes, kind).map(|[w, h]| w / h)
}

/// An image's width and height: a PNG's and a JPEG's pixels, an SVG's
/// `viewBox`, else its `width` and `height`; none when it does not say.
pub fn image_size(bytes: &[u8], kind: ImageKind) -> Option<[f64; 2]> {
    let (w, h) = match kind {
        ImageKind::Png | ImageKind::Jpeg => {
            let header = crate::image_header::read(bytes).ok()?;
            (f64::from(header.width), f64::from(header.height))
        }
        ImageKind::Svg => {
            let root = svg_root(bytes)?;
            let from_box = attribute(root, "viewBox").and_then(|b| {
                let v: Vec<f64> = b
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .filter(|p| !p.is_empty())
                    .filter_map(|p| p.parse().ok())
                    .collect();
                (v.len() == 4).then(|| (v[2], v[3]))
            });
            match from_box {
                Some(size) => size,
                None => (
                    svg_length(attribute(root, "width")?)?,
                    svg_length(attribute(root, "height")?)?,
                ),
            }
        }
    };
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some([w, h])
}

/// Where an image of this width per height goes in a box (its lower left
/// corner and size): whole, its proportions kept, in the box's middle; the
/// whole box when its proportions are not known.
pub fn fitted_box(at: P2, size: P2, aspect: Option<f64>) -> (P2, P2) {
    let Some(aspect) = aspect.filter(|a| a.is_finite() && *a > 0.0) else {
        return (at, size);
    };
    let (w, h) = if size[0] / size[1] > aspect {
        (size[1] * aspect, size[1])
    } else {
        (size[0], size[0] / aspect)
    };
    (
        [at[0] + (size[0] - w) / 2.0, at[1] + (size[1] - h) / 2.0],
        [w, h],
    )
}

impl BlockImage {
    /// The file's bytes and what they are, or why they are no image a
    /// title block holds.
    pub fn decoded(&self) -> Result<(Vec<u8>, ImageKind), String> {
        let bytes = crate::base64::decode(self.data.base64())
            .map_err(|e| format!("an image of its title block is no base64 data: {e}"))?;
        if bytes.len() > MAX_BLOCK_IMAGE {
            return Err(format!(
                "an image of its title block is {} kB, more than the {} kB a title block \
                 holds per image",
                bytes.len() >> 10,
                MAX_BLOCK_IMAGE >> 10
            ));
        }
        let kind = image_kind(&bytes)
            .ok_or_else(|| "an image of its title block is no PNG, JPEG or SVG image".to_owned())?;
        Ok((bytes, kind))
    }
}

/// A cell of a title block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateField {
    /// Written small in its upper left corner (`TITLE`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Its value: text with names in braces filled in from the design.
    pub text: String,
    /// Its lower left corner, mm from the block's lower left corner.
    pub at: P2,
    /// Its width and height, mm.
    pub size: P2,
    /// The value's height of capitals, mm (3.5 when left out); a value too
    /// wide for the cell is made smaller, then cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// The label's height of capitals, mm (2 when left out; mitcad#4505).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_height: Option<f64>,
    /// Where its label and value sit across the cell (left when left out;
    /// mitcad#4505).
    #[serde(default, skip_serializing_if = "FieldAlign::is_left")]
    pub align: FieldAlign,
    /// The value's Bold, Italic and Underline (mitcad#5430); Normal when
    /// left out.
    #[serde(default, skip_serializing_if = "TextStyle::is_normal")]
    pub style: TextStyle,
    /// The label's (mitcad#5430); Normal when left out.
    #[serde(default, skip_serializing_if = "TextStyle::is_normal")]
    pub label_style: TextStyle,
}

/// A revision table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionLayout {
    /// How many of the latest revisions it shows.
    #[serde(default = "default_rows")]
    pub rows: usize,
    /// Its columns' headings and widths (mitcad#5159): none, or four, for
    /// the revision's letter, description, date and author in that order
    /// ([`REVISION_HEADINGS`]). Left out, the table draws MitCad's own
    /// (REV 12 mm, DESCRIPTION the rest, DATE 24 mm, BY 28 mm), as every
    /// table before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<RevisionColumn>,
    /// Where it is drawn (mitcad#6259); above the title block when left
    /// out, as every table before.
    #[serde(default, skip_serializing_if = "RevisionPlace::is_above_block")]
    pub place: RevisionPlace,
}

/// Where a revision table is drawn (mitcad#6259).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionPlace {
    /// On the title block's top edge, its header at the bottom and the
    /// latest revision on top.
    #[default]
    AboveBlock,
    /// In the frame's upper right corner, its header on top and the
    /// revisions below it in order, the latest at the bottom.
    FrameTopRight,
}

impl RevisionPlace {
    pub fn is_above_block(&self) -> bool {
        *self == Self::AboveBlock
    }
}

/// A column of a revision table (mitcad#5159).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionColumn {
    /// Its heading, written in the table's header row (none when empty).
    #[serde(default)]
    pub heading: String,
    /// Its width, mm; left out, MitCad's ([`REVISION_WIDTHS`]), and the
    /// description's then takes what the table's width leaves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
}

/// A revision table's headings when its template gives none: the
/// revision's letter, description, date and author (mitcad#5159).
pub const REVISION_HEADINGS: [&str; 4] = ["REV", "DESCRIPTION", "DATE", "BY"];
/// A revision table's column widths when its template gives none, mm:
/// the description's (`None`) takes what the others leave of the table's
/// width (mitcad#5159).
pub const REVISION_WIDTHS: [Option<f64>; 4] = [Some(12.0), None, Some(24.0), Some(28.0)];
/// The narrowest a revision table's description is drawn, mm.
#[doc(hidden)]
pub const REVISION_MIN_DESCRIPTION: f64 = 10.0;

impl RevisionLayout {
    /// A table of `rows` with MitCad's columns.
    pub fn new(rows: usize) -> Self {
        Self {
            rows,
            columns: Vec::new(),
            place: RevisionPlace::default(),
        }
    }

    /// The height of all its rows and its header, mm.
    fn full_height(&self) -> f64 {
        REVISION_ROW * (self.rows.max(1) + 1) as f64
    }

    /// Its headings in the order of its columns: its own, else MitCad's.
    pub fn headings(&self) -> [String; 4] {
        std::array::from_fn(|i| match self.columns.get(i) {
            Some(column) => column.heading.clone(),
            None => REVISION_HEADINGS[i].to_owned(),
        })
    }

    /// Its columns' widths as drawn with a title block `width` wide, mm:
    /// each its own, else MitCad's; a description without a width takes
    /// what the others leave of the block's width (at least
    /// [`REVISION_MIN_DESCRIPTION`]).
    pub fn widths(&self, width: f64) -> [f64; 4] {
        let given: [Option<f64>; 4] = std::array::from_fn(|i| {
            self.columns
                .get(i)
                .and_then(|c| c.width)
                .or(REVISION_WIDTHS[i])
        });
        let others: f64 = [0, 2, 3].iter().filter_map(|&i| given[i]).sum();
        let rest = (width - others).max(REVISION_MIN_DESCRIPTION);
        std::array::from_fn(|i| given[i].unwrap_or(rest))
    }

    /// Its own width when its description has a width, mm: its columns'
    /// together, its right edge on the title block's; none while the
    /// description takes the rest and the table spans the block, as every
    /// table before.
    pub fn own_width(&self) -> Option<f64> {
        self.columns.get(1).and_then(|c| c.width)?;
        Some(self.widths(0.0).iter().sum())
    }

    /// Why its rows or columns cannot be, if they cannot.
    fn check(&self) -> Result<(), String> {
        if !(1..=50).contains(&self.rows) {
            return Err("a revision table shows 1 to 50 rows".to_owned());
        }
        if !self.columns.is_empty() && self.columns.len() != REVISION_HEADINGS.len() {
            return Err(
                "a revision table has four columns: the revision's letter, its description, \
                 its date and who made it"
                    .to_owned(),
            );
        }
        if self
            .columns
            .iter()
            .filter_map(|c| c.width)
            .any(|w| !(w.is_finite() && w > 0.0 && w <= 2000.0))
        {
            return Err(
                "a revision table's column is more than 0 and at most 2000 mm wide".to_owned(),
            );
        }
        Ok(())
    }
}

/// A row of a drawing's revision table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    /// `A`, `B`, …
    pub letter: String,
    pub description: String,
    /// YYYY-MM-DD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

impl Revision {
    pub fn check(&self) -> Result<(), String> {
        if self.letter.trim().is_empty() || self.letter.chars().any(char::is_whitespace) {
            return Err("a revision is named by a letter".to_owned());
        }
        if self.description.trim().is_empty() {
            return Err(format!("revision {} needs a description", self.letter));
        }
        Ok(())
    }
}

/// How far a title block's lines and cells may reach into the revision
/// table in the frame's corner, mm: less than the 0.1 mm lengths are shown
/// to, so that a block as high as the frame, its size typed, touches the
/// table and does not overlap it (mitcad#6259).
const CORNER_TOUCH: f64 = 0.05;
/// The lowest free band across the frame the views are placed in, mm
/// (mitcad#6259); the views keep 4 mm off either side of it.
const LOWEST_BAND: f64 = 20.0;
/// The lowest title block a refusal proposes, mm: the title block editor's
/// smallest Height.
const LOWEST_BLOCK: f64 = 5.0;

/// A length in a message: to 0.1 mm without trailing zeros (`266.7`,
/// `180`), as the title block editor's Width and Height show it
/// (mitcad#6259).
fn shown_mm(length: f64) -> f64 {
    (length * 10.0).round() / 10.0
}

/// What a title block draws, on the sheet: a line, or the box of a cell,
/// an image or the projection symbol.
enum BlockPart {
    Line(P2, P2),
    Box(P2, P2),
}

impl BlockPart {
    /// Whether it reaches into the box from `lo` to `hi` by more than
    /// [`CORNER_TOUCH`].
    fn reaches_into(&self, lo: P2, hi: P2) -> bool {
        let lo = lo.map(|v| v + CORNER_TOUCH);
        let hi = hi.map(|v| v - CORNER_TOUCH);
        match self {
            Self::Box(min, max) => (0..2).all(|k| min[k] < hi[k] && max[k] > lo[k]),
            // The part of the line inside the box along both axes.
            Self::Line(a, b) => {
                let (mut from, mut to) = (0.0_f64, 1.0_f64);
                for k in 0..2 {
                    let d = b[k] - a[k];
                    if d.abs() < 1e-12 {
                        if a[k] <= lo[k] || a[k] >= hi[k] {
                            return false;
                        }
                    } else {
                        let (s, t) = ((lo[k] - a[k]) / d, (hi[k] - a[k]) / d);
                        from = from.max(s.min(t));
                        to = to.min(s.max(t));
                    }
                }
                from < to
            }
        }
    }

    /// Its lowest and highest y.
    fn span(&self) -> (f64, f64) {
        match self {
            Self::Line(a, b) => (a[1].min(b[1]), a[1].max(b[1])),
            Self::Box(min, max) => (min[1], max[1]),
        }
    }
}

impl SheetTemplate {
    /// Why it cannot be used, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        let at = format!("template {}", self.id);
        if let Some(format) = &self.format
            && format != TEMPLATE_FORMAT
        {
            return Err(format!(
                "{at}: its format is {TEMPLATE_FORMAT}, not {format}"
            ));
        }
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "{at}: a template's id is letters, digits, '-' and '_'"
            ));
        }
        if self.name.trim().is_empty() {
            return Err(format!("{at}: a template needs a name"));
        }
        if !self.margins.iter().all(|m| m.is_finite() && *m >= 0.0) {
            return Err(format!("{at}: its margins are not negative"));
        }
        // The zones' letters and numbers stand in the margins
        // (mitcad#6959).
        if self.zones_shown() && self.margins.iter().any(|m| *m < ZONE_MARGIN) {
            return Err(format!(
                "{at}: its zones need margins of at least {ZONE_MARGIN}\u{a0}mm for their \
                 letters and numbers"
            ));
        }
        let block = &self.title_block;
        // A block it does not draw needs no size (mitcad#2325).
        if self.show_title_block
            && (!(block.width.is_finite() && block.width > 0.0)
                || !(block.height.is_finite() && block.height > 0.0))
        {
            return Err(format!("{at}: its title block has a size"));
        }
        if !block.lines.iter().all(BlockLine::finite)
            || !block
                .projection_symbol
                .iter()
                .flatten()
                .all(|v| v.is_finite())
        {
            return Err(format!("{at}: its lines and symbol are points"));
        }
        // A line's Pattern Scale (mitcad#6007).
        if !block.lines.iter().all(BlockLine::scale_valid) {
            return Err(format!(
                "{at}: a line's pattern scale is more than 0 and at most {MAX_PATTERN_SCALE}"
            ));
        }
        for image in &block.images {
            let finite = image.at.iter().chain(&image.size).all(|v| v.is_finite());
            if !finite || image.size[0] <= 0.0 || image.size[1] <= 0.0 {
                return Err(format!("{at}: an image of its title block has no box"));
            }
            image.decoded().map_err(|e| format!("{at}: {e}"))?;
        }
        for field in &block.fields {
            let finite = field.at.iter().chain(&field.size).all(|v| v.is_finite());
            if !finite || field.size[0] <= 0.0 || field.size[1] <= 0.0 {
                return Err(format!("{at}: the field {} has no cell", field.text));
            }
            if let Some(h) = field.height
                && !(h.is_finite() && h > 0.0)
            {
                return Err(format!("{at}: the field {} has no height", field.text));
            }
            if let Some(h) = field.label_height
                && !(h.is_finite() && h > 0.0)
            {
                return Err(format!(
                    "{at}: the label of the field {} has no height",
                    field.text
                ));
            }
        }
        for (i, property) in self.properties.iter().enumerate() {
            // One a template had before the name was filled in by itself is
            // kept (mitcad#8131); `edit_drawing_title_block` adds none.
            if !SHEET_COMPONENT_NAMES
                .iter()
                .any(|n| n.eq_ignore_ascii_case(property.name.trim()))
            {
                property_name_problem(&property.name).map_err(|e| format!("{at}: {e}"))?;
            }
            if self.properties[..i]
                .iter()
                .any(|p| p.name.trim().eq_ignore_ascii_case(property.name.trim()))
            {
                return Err(format!(
                    "{at}: it has two properties named {}",
                    property.name.trim()
                ));
            }
        }
        if let Some(table) = &self.revision_table {
            table.check().map_err(|e| format!("{at}: {e}"))?;
        }
        // Its tables' formats (mitcad#5676).
        self.table_formats
            .check()
            .map_err(|e| format!("{at}: {e}"))?;
        // Its own sheet size, as a drawing made with it starts.
        if let Some(size) = self.size {
            let (width, height) = size.oriented(Orientation::Landscape);
            self.fits(width, height)?;
        }
        Ok(())
    }

    /// Why it does not fit a sheet of this size, if it does not
    /// (mitcad#722: large margins on A4 gave a frame of negative width):
    /// its margins leave a frame, and its title block with the revision
    /// table's room fits in the frame. A template that draws no frame
    /// needs none, one that draws no title block has none to fit
    /// (mitcad#2325). A revision table in the frame's corner fits in the
    /// frame with all its rows and overlaps nothing the title block draws
    /// (mitcad#6259). A refusal gives its lengths to 0.1 mm and says what
    /// would fit; its sizes are written with × and nonbreaking spaces
    /// (mitcad#6393).
    pub fn fits(&self, width: f64, height: f64) -> Result<(), String> {
        let at = format!("template {}", self.id);
        let (min, max) = self.frame(width, height);
        let (w, h) = (max[0] - min[0], max[1] - min[1]);
        // As the messages show them (mitcad#6259).
        let (sheet_w, sheet_h) = (shown_mm(width), shown_mm(height));
        let (frame_w, frame_h) = (shown_mm(w), shown_mm(h));
        if self.show_frame && !(w > 0.0 && h > 0.0) {
            return Err(format!(
                "{at}: its margins leave no frame on a \
                 {sheet_w}\u{a0}×\u{a0}{sheet_h}\u{a0}mm sheet"
            ));
        }
        if !self.show_title_block {
            return Ok(());
        }
        let block = &self.title_block;
        let (block_w, block_h) = (shown_mm(block.width), shown_mm(block.height));
        let high = block.height + self.revision_room();
        if block.width > w + 1e-6 || high > h + 1e-6 {
            let high = shown_mm(high);
            let problem = format!(
                "{at}: its title block and revision table \
                 ({block_w}\u{a0}×\u{a0}{high}\u{a0}mm) do not fit in its frame \
                 ({frame_w}\u{a0}×\u{a0}{frame_h}\u{a0}mm) on a \
                 {sheet_w}\u{a0}×\u{a0}{sheet_h}\u{a0}mm sheet"
            );
            // Neither a lower block nor fewer rows help one too wide.
            return Err(if block.width > w + 1e-6 {
                problem
            } else {
                self.with_what_fits(problem, h)
            });
        }
        let corner = self.corner_table(width, height);
        // A table of its own width wider than its block reaches left of
        // it (mitcad#5159): it must stay in the frame too.
        let wide = match corner {
            Some((lo, hi)) => Some(hi[0] - lo[0]),
            None => self.revision_table.as_ref().and_then(|t| t.own_width()),
        };
        if let Some(wide) = wide
            && wide > w + 1e-6
        {
            let wide = shown_mm(wide);
            return Err(format!(
                "{at}: its revision table ({wide}\u{a0}mm wide) does not fit in its frame \
                 ({frame_w}\u{a0}mm wide) on a {sheet_w}\u{a0}×\u{a0}{sheet_h}\u{a0}mm sheet"
            ));
        }
        if let Some((lo, hi)) = corner {
            let (table_w, table_h) = (shown_mm(hi[0] - lo[0]), shown_mm(hi[1] - lo[1]));
            if hi[1] - lo[1] > h + 1e-6 {
                let problem = format!(
                    "{at}: its revision table ({table_w}\u{a0}×\u{a0}{table_h}\u{a0}mm) does \
                     not fit in its frame ({frame_w}\u{a0}×\u{a0}{frame_h}\u{a0}mm) on a \
                     {sheet_w}\u{a0}×\u{a0}{sheet_h}\u{a0}mm sheet"
                );
                return Err(self.with_what_fits(problem, h));
            }
            if self.block_reaches_into(lo, hi, width, height) {
                let problem = format!(
                    "{at}: its revision table ({table_w}\u{a0}×\u{a0}{table_h}\u{a0}mm) in the \
                     frame's upper right corner overlaps its title block \
                     ({block_w}\u{a0}×\u{a0}{block_h}\u{a0}mm)"
                );
                return Err(self.with_what_fits(problem, h));
            }
        }
        Ok(())
    }

    /// A refusal of a title block and a revision table that do not go
    /// together in a frame `h` high, with what would (mitcad#6259): the
    /// highest block with the table as it is, rounded down to 0.1 mm, and
    /// the most rows with the block as it is, each only when there is one.
    fn with_what_fits(&self, problem: String, h: f64) -> String {
        let table = self.revision_table.as_ref();
        let room = table.map_or(0.0, RevisionLayout::full_height);
        let high = ((h - room + 1e-6) * 10.0).floor() / 10.0;
        let rows = table.and_then(|t| {
            let rows = ((h - self.title_block.height + 1e-6) / REVISION_ROW).floor() - 1.0;
            (rows >= 1.0 && rows < t.rows as f64).then_some(rows as usize)
        });
        match (high >= LOWEST_BLOCK, rows) {
            (true, Some(1)) => format!(
                "{problem}. Make the title block at most {high}\u{a0}mm high, or show only 1 \
                 revision row."
            ),
            (true, Some(rows)) => format!(
                "{problem}. Make the title block at most {high}\u{a0}mm high, or show at most \
                 {rows} revision rows."
            ),
            (true, None) => {
                format!("{problem}. Make the title block at most {high}\u{a0}mm high.")
            }
            (false, Some(1)) => format!("{problem}. Show only 1 revision row."),
            (false, Some(rows)) => format!("{problem}. Show at most {rows} revision rows."),
            (false, None) => problem,
        }
    }

    /// What the title block draws inside its outline, on a sheet of this
    /// size.
    fn block_parts(&self, width: f64, height: f64) -> Vec<BlockPart> {
        let (corner, _) = self.title_box(width, height);
        let at = |p: P2| [corner[0] + p[0], corner[1] + p[1]];
        let boxed = |lo: P2, size: P2| {
            let lo = at(lo);
            BlockPart::Box(lo, [lo[0] + size[0], lo[1] + size[1]])
        };
        let block = &self.title_block;
        let lines = block.lines.iter().map(|l| {
            let [x0, y0, x1, y1] = l.points;
            BlockPart::Line(at([x0, y0]), at([x1, y1]))
        });
        let fields = block.fields.iter().map(|f| boxed(f.at, f.size));
        let images = block.images.iter().map(|i| boxed(i.at, i.size));
        // The projection symbol with its center lines, in either
        // projection: 2 to 18 mm right of its place, 3.2 mm up and down.
        let symbol = block
            .projection_symbol
            .iter()
            .map(|p| boxed([p[0] + 2.0, p[1] - 3.2], [16.0, 6.4]));
        lines.chain(fields).chain(images).chain(symbol).collect()
    }

    /// Whether the title block's outline or anything it draws reaches into
    /// this box of a sheet of this size (mitcad#6259). What is drawn
    /// counts, not the block's whole box: a template whose block is as high
    /// as its frame, its cells along the bottom, has room in its corner.
    fn block_reaches_into(&self, lo: P2, hi: P2, width: f64, height: f64) -> bool {
        let (min, max) = self.title_box(width, height);
        let (left, right) = ([min[0], max[1]], [max[0], min[1]]);
        let outline = [(min, right), (right, max), (max, left), (left, min)];
        outline
            .into_iter()
            .map(|(a, b)| BlockPart::Line(a, b))
            .chain(self.block_parts(width, height))
            .any(|part| part.reaches_into(lo, hi))
    }

    /// The box of a revision table in the frame's upper right corner with
    /// all its rows and its header, on a sheet of this size
    /// (mitcad#6259); none for a table above the title block, without a
    /// table or without a title block, as the table goes with it.
    pub fn corner_table(&self, width: f64, height: f64) -> Option<(P2, P2)> {
        let table = self
            .revision_table
            .as_ref()
            .filter(|t| self.show_title_block && t.place == RevisionPlace::FrameTopRight)?;
        let (min, max) = self.frame(width, height);
        let block = self.title_block.width.min(max[0] - min[0]);
        // As wide as the block, or as its columns when they need more.
        let columns: f64 = table.widths(block).iter().sum();
        let wide = match table.own_width() {
            Some(own) => own,
            None if columns > block + 1e-6 => columns,
            None => block,
        };
        Some(([max[0] - wide, max[1] - table.full_height()], max))
    }

    /// The bottom and the top of the band across the frame that views and
    /// the hole table are placed in, on a sheet of this size: from the
    /// title block with its revision table's room ([`Self::title_room`])
    /// up to the frame's top, or to the bottom of a revision table in the
    /// frame's corner (mitcad#6259). Under such a table a block that
    /// reaches up beside it, or is as high as the frame, leaves the highest
    /// band its lines and cells do; the whole frame under the table when
    /// they leave none.
    pub fn free_band(&self, width: f64, height: f64) -> (f64, f64) {
        let (min, max) = self.frame(width, height);
        let above_block = min[1] + self.title_room();
        let Some((table, _)) = self.corner_table(width, height) else {
            return (above_block, max[1]);
        };
        let top = table[1];
        if above_block <= top {
            return (above_block, top);
        }
        let (block_min, block_max) = self.title_box(width, height);
        // A line along the block's left or right edge leaves the band free.
        let on_side = |part: &BlockPart| {
            matches!(part, BlockPart::Line(a, b) if [block_min[0], block_max[0]]
                .iter()
                .any(|x| (a[0] - x).abs() <= CORNER_TOUCH && (b[0] - x).abs() <= CORNER_TOUCH))
        };
        let mut taken: Vec<(f64, f64)> = self
            .block_parts(width, height)
            .iter()
            .filter(|part| !on_side(part))
            .map(BlockPart::span)
            .filter(|(low, _)| *low < top)
            .collect();
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best = (min[1], min[1]);
        let mut reached = min[1];
        for (low, high) in taken.into_iter().chain([(top, top)]) {
            if low - reached > best.1 - best.0 {
                best = (reached, low);
            }
            reached = reached.max(high);
        }
        if best.1 - best.0 < LOWEST_BAND {
            return (min[1], top);
        }
        best
    }

    /// The frame's corners on a sheet of this size.
    pub fn frame(&self, width: f64, height: f64) -> (P2, P2) {
        let [left, bottom, right, top] = self.margins;
        ([left, bottom], [width - right, height - top])
    }

    /// Whether it marks its frame with zones (mitcad#6959): the marks stand
    /// along the frame, so a template without its frame has none.
    pub fn zones_shown(&self) -> bool {
        self.zones && self.show_frame
    }

    /// The title block's box on a sheet of this size: in the frame's lower
    /// right corner, no wider than the frame; where its layout goes also
    /// when it draws no block (the title block editor's box), the views
    /// keeping clear of [`Self::title_room`] only.
    pub fn title_box(&self, width: f64, height: f64) -> (P2, P2) {
        let (min, max) = self.frame(width, height);
        let w = self.title_block.width.min(max[0] - min[0]);
        (
            [max[0] - w, min[1]],
            [max[0], min[1] + self.title_block.height],
        )
    }

    /// The height its revision table takes above the title block when it
    /// shows all its rows and its header, mm; 0 without one. Views and the
    /// hole table keep clear of it from the start, so that the first
    /// revision overlaps nothing (mitcad#722). 0 without a title block
    /// too: the table goes with it (mitcad#2325); and 0 for a table in the
    /// frame's corner ([`Self::corner_table`], mitcad#6259).
    pub fn revision_room(&self) -> f64 {
        if !self.show_title_block {
            return 0.0;
        }
        self.revision_table
            .as_ref()
            .filter(|t| t.place.is_above_block())
            .map_or(0.0, RevisionLayout::full_height)
    }

    /// The height above the frame's bottom that views and the hole table
    /// keep clear of ([`Self::free_band`] with a revision table in the
    /// frame's corner): its title block's with its revision table's room;
    /// 0 when it draws no title block (mitcad#2325), the views' area then
    /// reaching the frame's bottom.
    pub fn title_room(&self) -> f64 {
        if self.show_title_block {
            self.title_block.height + self.revision_room()
        } else {
            0.0
        }
    }

    /// The names its fields fill in, each once, in order; none when it
    /// draws no title block (mitcad#2325).
    pub fn keys(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if !self.show_title_block {
            return out;
        }
        for field in &self.title_block.fields {
            for key in keys(&field.text) {
                if !out.contains(&key) {
                    out.push(key);
                }
            }
        }
        out
    }

    /// Its own property of this name (mitcad#4505), its case as typed or
    /// not.
    pub fn property(&self, name: &str) -> Option<&TemplateProperty> {
        let name = name.trim();
        self.properties
            .iter()
            .find(|p| p.name.trim().eq_ignore_ascii_case(name))
    }

    /// What a drawing's sheet keeps of it: without its file's format.
    pub fn for_sheet(mut self) -> Self {
        self.format = None;
        self
    }

    /// Its choice in commands and lists: a built-in one's id (`iso`), else
    /// `user:<id>` or `project:<id>`.
    pub fn choice(&self) -> String {
        match self.library.as_deref() {
            None | Some("builtin") => self.id.clone(),
            Some(library) => format!("{library}:{}", self.id),
        }
    }
}

/// Why a name cannot be a template's own property or a sheet's value of
/// one (mitcad#4505), if it cannot: it is empty, holds a brace, is a name
/// a field fills in by itself ([`TITLE_NAMES`]) or a parameter's
/// reference (`param:…`).
pub fn property_name_problem(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a property needs a name".to_owned());
    }
    if name.contains(['{', '}']) {
        return Err(format!("the property name {name} holds a brace"));
    }
    if TITLE_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(format!(
            "{name} is filled in by itself and cannot be a property of the template"
        ));
    }
    if name.to_ascii_lowercase().starts_with("param:") {
        return Err(format!(
            "{name} refers to a parameter and cannot be a property of the template"
        ));
    }
    Ok(())
}

/// Those of [`TITLE_NAMES`] that came when a template, a sheet or a
/// component could already have a property so named (mitcad#8131): one that
/// has keeps it, and its value goes before the name's own.
pub const SHEET_COMPONENT_NAMES: [&str; 2] = ["part_name", "sheet_part_number"];

/// A text with the names in its braces filled in by `value`; a brace that
/// is not closed stays as it is.
pub fn fill(text: &str, value: &mut dyn FnMut(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                out.push_str(&value(after[..close].trim()));
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The names in a text's braces.
pub fn keys(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    fill(text, &mut |key| {
        out.push(key.to_owned());
        String::new()
    });
    out
}

// --- Tables' formats kept in a template (mitcad#5676) ----------------------

/// The format of a table a template keeps for its kind (mitcad#5676):
/// every setting of a placed table but its place (its columns and their
/// order, sort, title, each column's width, alignment and header, row
/// height, header row and style, split, a bill of materials' rows and
/// grouping, a hole table's tags and origin, its dock when it was docked)
/// and its letters' height. In a file the table's settings without
/// `place`, with `height` beside them.
#[derive(Debug, Clone, PartialEq)]
pub struct TableFormat {
    /// The table's settings; their `place` is not kept (`[0, 0]`).
    pub settings: TableSettings,
    /// Its letters' height, paper mm; the drawing's when left out.
    pub height: Option<f64>,
}

impl TableFormat {
    /// The format of a table with these settings and letters' height: its
    /// place left out, its dock kept.
    pub fn of(settings: &TableSettings, height: Option<f64>) -> Self {
        let mut settings = settings.clone();
        settings.place = [0.0, 0.0];
        Self { settings, height }
    }

    /// A new table's settings in this format, placed there (a docked
    /// format's place is worked out from its dock when the sheet is
    /// drawn).
    pub fn placed(&self, place: P2) -> TableSettings {
        let mut settings = self.settings.clone();
        settings.place = place;
        settings
    }

    /// Why it cannot be a format of a table of this kind, if it cannot.
    pub fn check(&self, kind: AnnotationType) -> Result<(), String> {
        match kind {
            AnnotationType::PartsList => self.settings.check(false)?,
            AnnotationType::HoleTable => self.settings.check(true)?,
            AnnotationType::BendTable => self.settings.check_bends()?,
            _ => return Err(NOT_A_TABLE.to_owned()),
        }
        if let Some(height) = self.height {
            check_height(height)?;
        }
        Ok(())
    }
}

impl Serialize for TableFormat {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let value = serde_json::to_value(&self.settings).map_err(S::Error::custom)?;
        let serde_json::Value::Object(mut map) = value else {
            return Err(S::Error::custom("a table's settings are an object"));
        };
        map.remove("place");
        if let Some(height) = self.height {
            map.insert("height".to_owned(), serde_json::json!(height));
        }
        map.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for TableFormat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut map = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
        if map.contains_key("place") {
            return Err(D::Error::custom(
                "a template's table format has no place: a new table goes where it is placed",
            ));
        }
        let height = match map.remove("height") {
            None | Some(serde_json::Value::Null) => None,
            Some(value) => Some(value.as_f64().ok_or_else(|| {
                D::Error::custom("a table format's letters' height is a number of mm")
            })?),
        };
        map.insert("place".to_owned(), serde_json::json!([0.0, 0.0]));
        let settings = serde_json::from_value(serde_json::Value::Object(map))
            .map_err(|e| D::Error::custom(format!("a template's table format: {e}")))?;
        Ok(Self { settings, height })
    }
}

/// What a template's table format is refused for when it names no table.
const NOT_A_TABLE: &str = "a template keeps the format of a Bill of Materials, a Hole Table or a \
                           Bend Table only";

/// The table formats of a template (mitcad#5676), one per kind of table:
/// `parts_list` (a Bill of Materials), `hole_table` and `bend_table`; a
/// kind left out has none, its new tables starting with MitCad's
/// defaults. A Custom Table holds cells, not a format, and has none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableFormats {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts_list: Option<TableFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_table: Option<TableFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend_table: Option<TableFormat>,
    /// An inspection table's (mitcad#6963).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspection_table: Option<InspectionTableFormat>,
    /// A parameter table's (mitcad#8220); which parameters it lists stays
    /// the table's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter_table: Option<TableFormat>,
}

/// The format of an inspection table a template keeps (mitcad#6963): its
/// settings and letters' height as another table's, its own columns' names
/// and whether it has the final sign-off row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectionTableFormat {
    pub format: TableFormat,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_columns: Vec<String>,
    pub sign_off: bool,
}

impl InspectionTableFormat {
    /// The format of this table.
    pub fn of(table: &super::inspection_def::InspectionTable) -> Self {
        Self {
            format: TableFormat::of(&table.table, table.height),
            own_columns: table.own_columns.clone(),
            sign_off: table.sign_off,
        }
    }

    /// Why it cannot be kept, if it cannot.
    fn check(&self) -> Result<(), String> {
        super::inspection_def::check_table(&self.format.settings, &self.own_columns)?;
        self.format.height.map_or(Ok(()), check_height)
    }
}

impl TableFormats {
    /// Whether it keeps no format.
    pub fn is_empty(&self) -> bool {
        self.parts_list.is_none()
            && self.hole_table.is_none()
            && self.bend_table.is_none()
            && self.inspection_table.is_none()
            && self.parameter_table.is_none()
    }

    /// The format of a table of this kind, if it keeps one.
    pub fn get(&self, kind: AnnotationType) -> Option<&TableFormat> {
        match kind {
            AnnotationType::PartsList => self.parts_list.as_ref(),
            AnnotationType::HoleTable => self.hole_table.as_ref(),
            AnnotationType::BendTable => self.bend_table.as_ref(),
            _ => None,
        }
    }

    /// Keeps (or, with none, forgets) the format of a table of this kind.
    pub fn set(&mut self, kind: AnnotationType, format: Option<TableFormat>) -> Result<(), String> {
        let slot = match kind {
            AnnotationType::PartsList => &mut self.parts_list,
            AnnotationType::HoleTable => &mut self.hole_table,
            AnnotationType::BendTable => &mut self.bend_table,
            _ => return Err(NOT_A_TABLE.to_owned()),
        };
        *slot = format;
        Ok(())
    }

    /// The kinds it keeps a format of, in their order.
    pub fn kinds(&self) -> Vec<AnnotationType> {
        [
            AnnotationType::PartsList,
            AnnotationType::HoleTable,
            AnnotationType::BendTable,
        ]
        .into_iter()
        .filter(|kind| self.get(*kind).is_some())
        .collect()
    }

    /// Why its formats cannot be kept, if they cannot: each is checked as
    /// a table of its kind.
    pub fn check(&self) -> Result<(), String> {
        for kind in self.kinds() {
            if let Some(format) = self.get(kind) {
                format
                    .check(kind)
                    .map_err(|e| format!("its {} format: {e}", kind.key()))?;
            }
        }
        if let Some(format) = &self.inspection_table {
            format
                .check()
                .map_err(|e| format!("its inspection_table format: {e}"))?;
        }
        if let Some(format) = &self.parameter_table {
            format
                .settings
                .check_parameters()
                .and_then(|()| format.height.map_or(Ok(()), check_height))
                .map_err(|e| format!("its parameter_table format: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod table_format_tests {
    use super::*;
    use crate::drawing::tables_def::{CellAlign, HeaderRow};

    #[test]
    fn a_table_format_is_written_without_its_place_and_read_back() {
        let mut settings = TableSettings::at([250.0, 280.0]);
        settings.columns = vec!["item".to_owned(), "name".to_owned()];
        settings.header_row = HeaderRow::Bottom;
        settings.row_height = Some(8.0);
        settings
            .column_formats
            .entry("name".to_owned())
            .or_default()
            .align = CellAlign::Center;
        let format = TableFormat::of(&settings, Some(5.0));
        let written = serde_json::to_value(&format).unwrap();
        assert!(written.get("place").is_none(), "{written}");
        assert_eq!(written["height"], 5.0);
        assert_eq!(written["header_row"], "bottom");
        let back: TableFormat = serde_json::from_value(written).unwrap();
        assert_eq!(back, format);
        assert_eq!(back.placed([10.0, 20.0]).place, [10.0, 20.0]);
        assert_eq!(back.placed([10.0, 20.0]).columns, settings.columns);
        // A place in a template's format, or a field no table has: refused.
        let placed = serde_json::from_value::<TableFormat>(serde_json::json!({"place": [1, 2]}));
        assert!(placed.is_err());
        let unknown = serde_json::from_value::<TableFormat>(serde_json::json!({"colour": 1}));
        assert!(unknown.is_err());
    }

    #[test]
    fn table_formats_are_checked_per_kind_and_left_out_when_empty() {
        let mut formats = TableFormats::default();
        assert!(formats.is_empty());
        assert_eq!(
            serde_json::to_value(&formats).unwrap(),
            serde_json::json!({})
        );
        let mut holes = TableSettings::at([0.0, 0.0]);
        holes.columns = vec!["tag".to_owned(), "size".to_owned()];
        formats
            .set(
                AnnotationType::HoleTable,
                Some(TableFormat::of(&holes, None)),
            )
            .unwrap();
        assert!(formats.check().is_ok());
        assert_eq!(formats.kinds(), [AnnotationType::HoleTable]);
        assert!(formats.get(AnnotationType::PartsList).is_none());
        // A hole table's columns are no bend table's.
        formats
            .set(
                AnnotationType::BendTable,
                Some(TableFormat::of(&holes, None)),
            )
            .unwrap();
        let wrong = formats.check().unwrap_err();
        assert!(wrong.contains("bend_table"), "{wrong}");
        assert!(
            formats
                .set(AnnotationType::Balloon, None)
                .unwrap_err()
                .contains("Bill of Materials")
        );
    }
}
