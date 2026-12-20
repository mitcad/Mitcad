// SPDX-License-Identifier: MIT
//! The tables of a drafting drawing (mitcad#4733): layers, line types,
//! text styles, dimension styles and blocks, each entry with its handle
//! and name, as DXF's tables and block records hold them. Entities name
//! their entries by handle, so a rename changes the table only.
//!
//! A new drawing has what a DXF file needs (layer `0`, text style and
//! dimension style `Standard`) and the line types the sheets' pens draw
//! with (`DASHED`, `CENTER`, `PHANTOM`), from the line type set of its
//! measurement (mitcad#4900, [`linetype_library`]): the ISO set of a
//! metric drawing, the imperial set of an imperial one, standard names
//! only; the other line types of the set are loaded when wanted
//! ([`Tables::load_linetype`]). A drawing read from a file has the file's
//! tables only ([`Tables::empty`]).
//!
//! Beside them: multiline, multileader and table styles, groups and image
//! definitions ([`crate::styles`]), and the file's `CLASSES` as it has
//! them. Every entry keeps what it carries for other applications
//! ([`Attached`]).

use std::collections::BTreeMap;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use mitcad_geom2d::geometry::P2;

use crate::annotation::ScaleEntry;
use crate::blocks::BlockEdit;
use crate::entity::{Color, Entity, Insert, Lineweight, is_default, is_one, is_true, one, yes};
use crate::handle::{Handle, HandleSeed};
use crate::header::Measurement;
use crate::kinds::Tolerance;
use crate::layers::LayerSnapshot;
use crate::named_views::{NamedView, ViewWindow};
use crate::outline::{LETTER_WIDTH, turned_box};
use crate::raw::{Attached, RawGroup, no_handle};
use crate::rect::Rect;
use crate::store::Store;
use crate::styles::{Group, ImageDef, MLeaderStyle, MLineStyle, TableStyle};
use crate::ucs::NamedUcs;

/// An entry of a table: its handle and its name.
pub trait TableEntry: Clone {
    fn handle(&self) -> Handle;
    fn name(&self) -> &str;
}

/// A table: its entries by handle. Saved as a list in handle order; a
/// handle met twice is refused.
#[derive(Clone, Debug, PartialEq)]
pub struct Table<T> {
    entries: BTreeMap<Handle, T>,
}

impl<T> Default for Table<T> {
    fn default() -> Self {
        Table {
            entries: BTreeMap::new(),
        }
    }
}

impl<T: TableEntry> Table<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, h: Handle) -> bool {
        self.entries.contains_key(&h)
    }

    pub fn get(&self, h: Handle) -> Option<&T> {
        self.entries.get(&h)
    }

    pub fn get_mut(&mut self, h: Handle) -> Option<&mut T> {
        self.entries.get_mut(&h)
    }

    /// The entry of this name; names compare without case, as in DXF.
    pub fn by_name(&self, name: &str) -> Option<&T> {
        let name = name.to_lowercase();
        self.entries
            .values()
            .find(|e| e.name().to_lowercase() == name)
    }

    /// Adds an entry, or replaces the one with its handle (returned).
    pub fn insert(&mut self, entry: T) -> Option<T> {
        self.entries.insert(entry.handle(), entry)
    }

    pub fn remove(&mut self, h: Handle) -> Option<T> {
        self.entries.remove(&h)
    }

    /// The entries in handle order.
    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        self.entries.values()
    }

    pub fn handles(&self) -> impl Iterator<Item = Handle> + '_ {
        self.entries.keys().copied()
    }
}

impl<T: Serialize> Serialize for Table<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.entries.values())
    }
}

impl<'de, T: TableEntry + Deserialize<'de>> Deserialize<'de> for Table<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let list = Vec::<T>::deserialize(deserializer)?;
        let mut table = Table::new();
        for entry in list {
            let (h, name) = (entry.handle(), entry.name().to_string());
            if table.insert(entry).is_some() {
                return Err(D::Error::custom(format!(
                    "two table entries have the handle {h} (one of them “{name}”)"
                )));
            }
        }
        Ok(table)
    }
}

/// A layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// DXF 5.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// DXF 62 and 420: an indexed or a true colour (never by layer or by
    /// block).
    pub color: Color,
    /// DXF 6: the line type's entry.
    pub linetype: Handle,
    /// DXF 370.
    #[serde(default = "default_weight", skip_serializing_if = "is_default_weight")]
    pub lineweight: Lineweight,
    /// DXF 440: the alpha of its entities (255 opaque); None for opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
    /// DXF 62 negative.
    #[serde(default, skip_serializing_if = "is_default")]
    pub off: bool,
    /// DXF 70, bit 1.
    #[serde(default, skip_serializing_if = "is_default")]
    pub frozen: bool,
    /// DXF 70, bit 4.
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
    /// DXF 290.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub plot: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// DXF 390: its plot style name (a raw object of the drawing); none
    /// when 0.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub plot_style: Handle,
    #[serde(flatten)]
    pub attached: Attached,
}

fn default_weight() -> Lineweight {
    Lineweight::Default
}

fn is_default_weight(w: &Lineweight) -> bool {
    *w == Lineweight::Default
}

impl TableEntry for Layer {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A line type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Linetype {
    /// DXF 5.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// DXF 3.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// DXF 49, in the drawing's unit: dashes positive, gaps negative,
    /// dots 0; empty for a continuous line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pattern: Vec<f64>,
    /// A complex line type's shapes and texts (DXF 74 to 9, mitcad#4903),
    /// each drawn where its pattern entry starts; empty for a simple one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<LinetypeElement>,
    #[serde(flatten)]
    pub attached: Attached,
}

/// A shape or a text of a complex line type (mitcad#4903): drawn at the
/// start of its pattern entry, moved by its offset along and across the
/// line, turned with the line (or from the X axis when its rotation is
/// absolute) and scaled with the pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinetypeElement {
    /// The pattern entry (DXF 49, its index in [`Linetype::pattern`]) it
    /// is drawn at.
    pub dash: usize,
    /// What it draws: a shape (DXF 74 bit 4, 75) or a text (bit 2, 9).
    pub mark: LinetypeMark,
    /// DXF 340: the `STYLE` entry, a shape file's for a shape (kept as a
    /// raw object) or a text style for a text.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub style: Handle,
    /// The file of that entry (its DXF 3): the shape file a shape is
    /// drawn from; a text's style font when the text style is gone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    /// DXF 46: a shape's size, a text's height (times the text style's
    /// own height when it has one).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    /// DXF 50, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    /// DXF 74 bit 1: the rotation is from the X axis, not from the line.
    #[serde(default, skip_serializing_if = "is_default")]
    pub absolute: bool,
    /// DXF 44 and 45: along and across the line, in the drawing's unit as
    /// the pattern.
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset: P2,
}

/// What a complex line type's element draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LinetypeMark {
    /// A shape of a shape file, by its number (DXF 75).
    Shape { code: u32 },
    /// A text (DXF 9).
    Text { text: String },
}

impl LinetypeElement {
    /// DXF 74: 1 absolute rotation, 2 a text, 4 a shape.
    pub fn dxf_flags(&self) -> u8 {
        let kind = match self.mark {
            LinetypeMark::Shape { .. } => 4,
            LinetypeMark::Text { .. } => 2,
        };
        kind | u8::from(self.absolute)
    }
}

impl Linetype {
    /// DXF 40: the length of the whole pattern.
    pub fn length(&self) -> f64 {
        self.pattern.iter().map(|d| d.abs()).sum()
    }
}

impl TableEntry for Linetype {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A text style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    /// DXF 5.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// DXF 3: the font's file or family; empty for the drawing's own font
    /// (the one the sheets write with).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    /// DXF 4: the font of Asian letters.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub big_font: String,
    /// DXF 40: 0 when each text gives its own height.
    #[serde(default, skip_serializing_if = "is_default")]
    pub height: f64,
    /// DXF 41.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub width_factor: f64,
    /// DXF 50, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub oblique: f64,
    /// DXF 71: 2 backwards, 4 upside down.
    #[serde(default, skip_serializing_if = "is_default")]
    pub flags: u8,
    #[serde(flatten)]
    pub attached: Attached,
}

impl TableEntry for TextStyle {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A value of a DXF group a table keeps without knowing it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DxfValue {
    Int(i64),
    Real(f64),
    Text(String),
}

/// A dimension style: the dimension variables MitCad draws with, by their
/// DXF names and groups; other groups a file brings are kept in `extra`.
/// A new `Standard` takes the usual ISO values for a 2.5 mm text (the
/// sheet's dimension standard replaces them, mitcad#4745).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DimStyle {
    /// DXF 105.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// DIMSCALE, DXF 40.
    pub scale: f64,
    /// DIMASZ, DXF 41: the arrows' length.
    pub arrow_size: f64,
    /// DIMEXO, DXF 42: the gap between the measured point and an extension
    /// line.
    pub extension_offset: f64,
    /// DIMDLI, DXF 43: the step between baseline dimensions.
    pub baseline_spacing: f64,
    /// DIMEXE, DXF 44: how far an extension line goes past the dimension
    /// line.
    pub extension_beyond: f64,
    /// DIMTXT, DXF 140.
    pub text_height: f64,
    /// DIMCEN, DXF 141: the centre marks' size (negative: with lines).
    pub center_mark: f64,
    /// DIMGAP, DXF 147: the gap around the text.
    pub text_gap: f64,
    /// DIMLFAC, DXF 144: the factor of the lengths measured.
    pub length_factor: f64,
    /// DIMDEC, DXF 271: decimals of lengths.
    pub decimals: u8,
    /// DIMADEC, DXF 179: decimals of angles.
    pub angle_decimals: u8,
    /// DIMTAD, DXF 77: 0 centred on the dimension line, 1 above it.
    pub text_above: u8,
    /// DIMTIH, DXF 73: text inside the extension lines horizontal.
    pub text_inside_horizontal: bool,
    /// DIMTOH, DXF 74: text outside them horizontal.
    pub text_outside_horizontal: bool,
    /// DIMZIN, DXF 78: which zeros are left out (8: trailing ones).
    pub zeros: u8,
    /// DIMDSEP, DXF 278: the decimal separator.
    pub decimal_separator: char,
    /// DIMTXSTY, DXF 340: the text style's entry.
    pub text_style: Handle,
    /// DIMBLK, DXF 342: the arrows' block; None for the closed filled
    /// arrow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow_block: Option<Handle>,
    /// DIMCLRD, DXF 176.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dimension_line_color: Color,
    /// DIMCLRE, DXF 177.
    #[serde(default, skip_serializing_if = "is_default")]
    pub extension_line_color: Color,
    /// DIMCLRT, DXF 178.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text_color: Color,
    /// DIMLWD, DXF 371.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dimension_line_weight: Lineweight,
    /// DIMLWE, DXF 372.
    #[serde(default, skip_serializing_if = "is_default")]
    pub extension_line_weight: Lineweight,
    /// DIMPOST, DXF 3: the text around the measurement (`<>` for it).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text_format: String,
    /// Other groups, by group code.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<u16, DxfValue>,
    #[serde(flatten)]
    pub attached: Attached,
}

impl DimStyle {
    /// A style with the usual ISO values for a 2.5 mm text.
    pub fn iso(handle: Handle, name: &str, text_style: Handle) -> DimStyle {
        DimStyle {
            handle,
            name: name.to_string(),
            scale: 1.0,
            arrow_size: 2.5,
            extension_offset: 0.625,
            baseline_spacing: 3.75,
            extension_beyond: 1.25,
            text_height: 2.5,
            center_mark: 2.5,
            text_gap: 0.625,
            length_factor: 1.0,
            decimals: 2,
            angle_decimals: 0,
            text_above: 1,
            text_inside_horizontal: false,
            text_outside_horizontal: false,
            zeros: 8,
            decimal_separator: '.',
            text_style,
            arrow_block: None,
            dimension_line_color: Color::ByBlock,
            extension_line_color: Color::ByBlock,
            text_color: Color::ByBlock,
            dimension_line_weight: Lineweight::ByBlock,
            extension_line_weight: Lineweight::ByBlock,
            text_format: String::new(),
            extra: BTreeMap::new(),
            attached: Attached::default(),
        }
    }
}

impl TableEntry for DimStyle {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A block: its definition (DXF's block record and `BLOCK`) and its
/// entities. The entities are saved apart from the tables, in chunks as a
/// space's are ([`crate::save`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockDef {
    /// The block record's handle (DXF 5), which block references name.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// DXF 10: the point placed at a reference's insertion point.
    #[serde(default, skip_serializing_if = "is_default")]
    pub base: P2,
    /// DXF 4.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// DXF 70, bit 1: made by the program (a dimension's or a hatch's
    /// block), with a name starting `*`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub anonymous: bool,
    /// DXF 70, bit 2: it has attribute definitions.
    #[serde(default, skip_serializing_if = "is_default")]
    pub attributes: bool,
    /// DXF 1: the drawing an external reference names.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub xref_path: String,
    /// DXF 70, bit 8: an external reference attached as an overlay
    /// (mitcad#4755, [`crate::xref`]).
    #[serde(default, skip_serializing_if = "is_default")]
    pub overlay: bool,
    /// What an external reference's file held when it was loaded
    /// (mitcad#5215): the SHA-256 of its bytes, so that Edit Reference
    /// refuses a file changed since ([`crate::xref::edit`]); empty when
    /// not known. Not DXF's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub xref_stamp: String,
    /// The handle of its `BLOCK` record (DXF 5) when the file has a block
    /// record apart from it; none when 0.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub begin: Handle,
    /// The handle of its `ENDBLK` record; none when 0.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub end: Handle,
    /// Its block record's groups but its handle and name (units,
    /// explodability, preview, layout), as the file has them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub record: Vec<RawGroup>,
    #[serde(flatten)]
    pub attached: Attached,
    #[serde(skip)]
    pub entities: Store<Entity>,
}

impl BlockDef {
    pub fn new(handle: Handle, name: &str, base: P2) -> BlockDef {
        BlockDef {
            handle,
            name: name.to_string(),
            base,
            description: String::new(),
            anonymous: false,
            attributes: false,
            xref_path: String::new(),
            overlay: false,
            xref_stamp: String::new(),
            begin: Handle::NONE,
            end: Handle::NONE,
            record: Vec::new(),
            attached: Attached::default(),
            entities: Store::new(),
        }
    }
}

impl TableEntry for BlockDef {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// The tables of a drawing, with the entries new entities take (DXF's
/// `$CLAYER`, `$TEXTSTYLE`, `$DIMSTYLE`). Saved as they are, but the
/// blocks' entities apart ([`crate::save`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tables {
    pub layers: Table<Layer>,
    pub linetypes: Table<Linetype>,
    pub text_styles: Table<TextStyle>,
    pub dim_styles: Table<DimStyle>,
    #[serde(skip)]
    pub blocks: Table<BlockDef>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub mline_styles: Table<MLineStyle>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub mleader_styles: Table<MLeaderStyle>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub table_styles: Table<TableStyle>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub groups: Table<Group>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub image_defs: Table<ImageDef>,
    /// The file's `CLASSES`, each its groups as the file has them: what a
    /// writer needs for the applications' objects kept raw.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<Vec<RawGroup>>,
    /// The layer new entities take; none when the drawing has no layer.
    pub current_layer: Handle,
    /// The text style new texts take; none when it has no text style.
    pub current_text_style: Handle,
    /// The dimension style new dimensions take; none when it has none.
    pub current_dim_style: Handle,
    /// The layers' states before Isolate, which Unisolate gives back
    /// (mitcad#4743); none when no layers are isolated. Saved, left out
    /// when none: an older reader passes it over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolation: Option<LayerSnapshot>,
    /// The layers' states before each of their last changes, latest last,
    /// for Layer Previous (mitcad#4743): this session's, not saved.
    #[serde(skip)]
    pub layer_history: Vec<LayerSnapshot>,
    /// The block being edited in place (mitcad#4747); none when no block
    /// is. Saved, left out when none: an older reader passes it over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_edit: Option<BlockEdit>,
    /// The drawing's annotation scale list (mitcad#4901,
    /// [`crate::annotation`]); empty for the standard list of its
    /// measurement. Saved, left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<ScaleEntry>,
    /// The named user coordinate systems (mitcad#4902, DXF's `UCS`
    /// table). Saved, left out when none: an older reader passes it over.
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub ucss: Table<NamedUcs>,
    /// The plot style tables loaded into the drawing (mitcad#4749,
    /// [`crate::plot`]), which its sheets' plot settings name before
    /// MitCad's own. Saved, left out when none: an older reader passes
    /// them over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plot_style_tables: Vec<crate::plot::PlotStyleTable>,
    /// Each sheet's plot settings by its paper space's key (mitcad#4749);
    /// a sheet without its own plots with the defaults. Saved, left out
    /// when none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plot_settings: BTreeMap<String, crate::plot::PlotSettings>,
    /// The PDF underlays' definitions (mitcad#5219, `PDFDEFINITION`), each
    /// with its page as read. Saved, left out when none: an older reader
    /// passes them over.
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub pdf_defs: Table<crate::styles::PdfDef>,
    /// The named views (mitcad#5226, DXF's `VIEW` table,
    /// [`crate::named_views`]). Saved, left out when none: an older
    /// reader passes them over.
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub views: Table<NamedView>,
    /// The model space's active view (mitcad#5226): the window the Model
    /// tab opens on, a file's `*ACTIVE` viewport; none for the extents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_view: Option<ViewWindow>,
}

/// A line type of a set: its name, description and DXF pattern.
pub type LinetypeDef = (&'static str, &'static str, &'static [f64]);

/// The ISO set (mitcad#4900), millimetres: `CENTER`, `HIDDEN`, `DASHED`
/// and `PHANTOM` in their metric lengths and ISO 128's line types 02 to 15
/// for a pen of 1 mm (`ACAD_ISO02W100`, the names DXF files give them;
/// dash 12, long dash 24, short dash 6, gap 3, space 18, dots 0).
pub const ISO_LINETYPES: [LinetypeDef; 19] = [
    ("Continuous", "Solid line", &[]),
    (
        "CENTER",
        "Center ____ _ ____ _ ____ _",
        &[31.75, -6.35, 6.35, -6.35],
    ),
    ("HIDDEN", "Hidden __ __ __ __", &[6.35, -3.175]),
    ("DASHED", "Dashed __ __ __ __", &[12.7, -6.35]),
    (
        "PHANTOM",
        "Phantom ______  __  __  ______",
        &[31.75, -6.35, 6.35, -6.35, 6.35, -6.35],
    ),
    ("ACAD_ISO02W100", "ISO dash __ __ __", &[12.0, -3.0]),
    (
        "ACAD_ISO03W100",
        "ISO dash space __    __    __",
        &[12.0, -18.0],
    ),
    (
        "ACAD_ISO04W100",
        "ISO long-dash dot ____ . ____ .",
        &[24.0, -3.0, 0.0, -3.0],
    ),
    (
        "ACAD_ISO05W100",
        "ISO long-dash double-dot ____ .. ____ ..",
        &[24.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    ),
    (
        "ACAD_ISO06W100",
        "ISO long-dash triple-dot ____ ... ____ ...",
        &[24.0, -3.0, 0.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    ),
    ("ACAD_ISO07W100", "ISO dot . . . . . .", &[0.0, -3.0]),
    (
        "ACAD_ISO08W100",
        "ISO long-dash short-dash ____ __ ____ __",
        &[24.0, -3.0, 6.0, -3.0],
    ),
    (
        "ACAD_ISO09W100",
        "ISO long-dash double-short-dash ____ __ __ ____",
        &[24.0, -3.0, 6.0, -3.0, 6.0, -3.0],
    ),
    (
        "ACAD_ISO10W100",
        "ISO dash dot __ . __ .",
        &[12.0, -3.0, 0.0, -3.0],
    ),
    (
        "ACAD_ISO11W100",
        "ISO double-dash dot __ __ . __ __ .",
        &[12.0, -3.0, 12.0, -3.0, 0.0, -3.0],
    ),
    (
        "ACAD_ISO12W100",
        "ISO dash double-dot __ . . __ . .",
        &[12.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    ),
    (
        "ACAD_ISO13W100",
        "ISO double-dash double-dot __ __ . . __ __ . .",
        &[12.0, -3.0, 12.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    ),
    (
        "ACAD_ISO14W100",
        "ISO dash triple-dot __ . . . __ . . .",
        &[12.0, -3.0, 0.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    ),
    (
        "ACAD_ISO15W100",
        "ISO double-dash triple-dot __ __ . . . __ __ . . .",
        &[12.0, -3.0, 12.0, -3.0, 0.0, -3.0, 0.0, -3.0, 0.0, -3.0],
    ),
];

/// The imperial set (mitcad#4900), inches.
pub const IMPERIAL_LINETYPES: [LinetypeDef; 9] = [
    ("Continuous", "Solid line", &[]),
    (
        "CENTER",
        "Center ____ _ ____ _ ____ _",
        &[1.25, -0.25, 0.25, -0.25],
    ),
    ("HIDDEN", "Hidden __ __ __ __", &[0.25, -0.125]),
    ("DASHED", "Dashed __ __ __ __", &[0.5, -0.25]),
    (
        "PHANTOM",
        "Phantom ______  __  __  ______",
        &[1.25, -0.25, 0.25, -0.25, 0.25, -0.25],
    ),
    ("DOT", "Dot . . . . . . . .", &[0.0, -0.25]),
    (
        "DASHDOT",
        "Dash dot __ . __ . __ .",
        &[0.5, -0.25, 0.0, -0.25],
    ),
    (
        "DIVIDE",
        "Divide ____ . . ____ . .",
        &[0.5, -0.25, 0.0, -0.25, 0.0, -0.25],
    ),
    (
        "BORDER",
        "Border __ __ . __ __ .",
        &[0.5, -0.25, 0.5, -0.25, 0.0, -0.25],
    ),
];

/// The line type set of a measurement.
pub fn linetype_library(measurement: Measurement) -> &'static [LinetypeDef] {
    match measurement {
        Measurement::Metric => &ISO_LINETYPES,
        Measurement::Imperial => &IMPERIAL_LINETYPES,
    }
}

/// The line types a new drawing has, of its set: `Continuous` and those
/// the sheets' pens draw with.
const NEW_DRAWING_LINETYPES: [&str; 4] = ["Continuous", "DASHED", "CENTER", "PHANTOM"];

/// The non-standard name a new drawing gave the long-dash dotted line type
/// before mitcad#4900 (saved forms before version 3), and its pattern.
pub const OLD_CHAIN: (&str, &[f64]) = ("CHAIN", &[12.0, -1.5, 0.5, -1.5]);

impl Tables {
    /// The tables of a new metric drawing, their handles from `seed`.
    pub fn new(seed: &mut HandleSeed) -> Tables {
        Tables::for_measurement(seed, Measurement::Metric)
    }

    /// The tables of a new drawing of a measurement, their handles from
    /// `seed`: its line types from that measurement's set.
    pub fn for_measurement(seed: &mut HandleSeed, measurement: Measurement) -> Tables {
        let library = linetype_library(measurement);
        let mut linetypes = Table::new();
        let mut continuous = Handle::NONE;
        for (name, description, pattern) in NEW_DRAWING_LINETYPES
            .iter()
            .filter_map(|n| library.iter().find(|(name, ..)| name == n))
        {
            let handle = seed.next_handle();
            if continuous.is_none() {
                continuous = handle;
            }
            linetypes.insert(Linetype {
                handle,
                name: name.to_string(),
                description: description.to_string(),
                pattern: pattern.to_vec(),
                elements: Vec::new(),
                attached: Attached::default(),
            });
        }
        let layer = seed.next_handle();
        let mut layers = Table::new();
        layers.insert(Layer {
            handle: layer,
            name: "0".to_string(),
            color: Color::Index(7),
            linetype: continuous,
            lineweight: Lineweight::Default,
            alpha: None,
            off: false,
            frozen: false,
            locked: false,
            plot: true,
            description: String::new(),
            plot_style: Handle::NONE,
            attached: Attached::default(),
        });
        let text_style = seed.next_handle();
        let mut text_styles = Table::new();
        text_styles.insert(TextStyle {
            handle: text_style,
            name: "Standard".to_string(),
            font: String::new(),
            big_font: String::new(),
            height: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            flags: 0,
            attached: Attached::default(),
        });
        let dim_style = seed.next_handle();
        let mut dim_styles = Table::new();
        dim_styles.insert(DimStyle::iso(dim_style, "Standard", text_style));
        Tables {
            layers,
            linetypes,
            text_styles,
            dim_styles,
            current_layer: layer,
            current_text_style: text_style,
            current_dim_style: dim_style,
            ..Tables::empty()
        }
    }

    /// Adds a line type of a measurement's set by its name (any case),
    /// with a new handle from `seed`; the one of that name when the tables
    /// have it already. None when the set has no such line type.
    pub fn load_linetype(
        &mut self,
        seed: &mut HandleSeed,
        name: &str,
        measurement: Measurement,
    ) -> Option<Handle> {
        if let Some(have) = self.linetypes.by_name(name) {
            return Some(have.handle);
        }
        let (name, description, pattern) = linetype_library(measurement)
            .iter()
            .find(|(n, ..)| n.eq_ignore_ascii_case(name))?;
        let handle = seed.next_handle();
        self.linetypes.insert(Linetype {
            handle,
            name: name.to_string(),
            description: description.to_string(),
            pattern: pattern.to_vec(),
            elements: Vec::new(),
            attached: Attached::default(),
        });
        Some(handle)
    }

    /// Gives the line type a new drawing named `CHAIN` before mitcad#4900
    /// its standard name `CENTER` (a saved form before version 3), unless
    /// the tables have a `CENTER` already; its pattern stays. Whether it
    /// renamed one.
    pub fn rename_old_chain(&mut self) -> bool {
        if self.linetypes.by_name("CENTER").is_some() {
            return false;
        }
        let Some(handle) = self
            .linetypes
            .by_name(OLD_CHAIN.0)
            .filter(|l| l.pattern == OLD_CHAIN.1)
            .map(|l| l.handle)
        else {
            return false;
        };
        match self.linetypes.get_mut(handle) {
            Some(l) => {
                l.name = "CENTER".to_string();
                true
            }
            None => false,
        }
    }

    /// Tables without an entry (a drawing read from a file starts so, to
    /// have the file's entries only).
    pub fn empty() -> Tables {
        Tables {
            layers: Table::new(),
            linetypes: Table::new(),
            text_styles: Table::new(),
            dim_styles: Table::new(),
            blocks: Table::new(),
            mline_styles: Table::new(),
            mleader_styles: Table::new(),
            table_styles: Table::new(),
            groups: Table::new(),
            image_defs: Table::new(),
            classes: Vec::new(),
            current_layer: Handle::NONE,
            current_text_style: Handle::NONE,
            current_dim_style: Handle::NONE,
            isolation: None,
            layer_history: Vec::new(),
            block_edit: None,
            scales: Vec::new(),
            ucss: Table::new(),
            plot_style_tables: Vec::new(),
            plot_settings: BTreeMap::new(),
            pdf_defs: Table::new(),
            views: Table::new(),
            active_view: None,
        }
    }

    /// Every handle the tables use, the blocks' records and entities'
    /// (and what those own) too.
    pub fn handles(&self) -> Vec<Handle> {
        let mut out: Vec<Handle> = Vec::new();
        out.extend(self.layers.handles());
        out.extend(self.linetypes.handles());
        out.extend(self.text_styles.handles());
        out.extend(self.dim_styles.handles());
        out.extend(self.mline_styles.handles());
        out.extend(self.mleader_styles.handles());
        out.extend(self.table_styles.handles());
        out.extend(self.groups.handles());
        out.extend(self.image_defs.handles());
        // The named user coordinate systems (mitcad#4902).
        out.extend(self.ucss.handles());
        // The PDF underlays' definitions (mitcad#5219).
        out.extend(self.pdf_defs.handles());
        // The named views (mitcad#5226).
        out.extend(self.views.handles());
        for block in self.blocks.iter() {
            out.push(block.handle);
            out.extend(
                [block.begin, block.end]
                    .into_iter()
                    .filter(|h| !h.is_none()),
            );
            out.extend(block.entities.handles());
            for e in block.entities.iter() {
                e.push_owned_handles(&mut out);
            }
        }
        out
    }

    /// The rectangle a tolerance's frames take: a row of boxes of its
    /// dimension style's text height for each frame (`^J` between them),
    /// from its point along its direction. None without the style or a
    /// text height.
    pub fn tolerance_extent(&self, t: &Tolerance) -> Option<Rect> {
        let style = self.dim_styles.get(t.style)?;
        let factor = if style.scale > 0.0 { style.scale } else { 1.0 };
        let h = style.text_height * factor;
        if !(h.is_finite() && h > 0.0) {
            return None;
        }
        let frames: Vec<&str> = t.text.split("^J").collect();
        let widest = frames
            .iter()
            .map(|f| {
                let boxes = f.matches("%%v").count() + 1;
                let letters = f
                    .replace("%%v", "")
                    .chars()
                    .filter(|c| !matches!(c, '{' | '}'))
                    .count();
                letters as f64 * h * LETTER_WIDTH + boxes as f64 * h
            })
            .fold(0.0, f64::max);
        let height = frames.len() as f64 * 2.0 * h;
        let rotation = t.direction[1].atan2(t.direction[0]);
        let corners = turned_box(t.at, [0.0, h - height], widest, height, rotation);
        Rect::of_points(corners).filter(Rect::is_finite)
    }

    /// The rectangle a block reference takes: its block's entities moved
    /// from the block's base point to the reference's, scaled, turned and
    /// repeated over its rows and columns. None without the block or when
    /// the block has nothing bounded.
    pub fn insert_extent(&self, insert: &Insert) -> Option<Rect> {
        let block = self.blocks.get(insert.block)?;
        let bounds = block.entities.bounds()?;
        let (s, c) = insert.rotation.sin_cos();
        let columns = [
            0.0,
            f64::from(insert.columns.max(1) - 1) * insert.column_spacing,
        ];
        let rows = [0.0, f64::from(insert.rows.max(1) - 1) * insert.row_spacing];
        let mut points: Vec<P2> = Vec::with_capacity(16);
        for corner in bounds.corners() {
            let x = (corner[0] - block.base[0]) * insert.scale[0];
            let y = (corner[1] - block.base[1]) * insert.scale[1];
            for dx in columns {
                for dy in rows {
                    let (x, y) = (x + dx, y + dy);
                    points.push([insert.at[0] + x * c - y * s, insert.at[1] + x * s + y * c]);
                }
            }
        }
        Rect::of_points(points).filter(Rect::is_finite)
    }

    /// [`Tables::insert_extent`] of a reference clipped by `clip`
    /// (mitcad#5215): the extent of what it shows of its block's box
    /// (mitcad#5314, [`Tables::clip_area`]): within the boundary, outside
    /// an inverted one; its block's whole for a clip turned off. None when
    /// nothing shows.
    pub fn insert_extent_clipped(
        &self,
        insert: &Insert,
        clip: Option<&crate::xref::clip::XClip>,
    ) -> Option<Rect> {
        match self.clip_area(insert, clip) {
            Some(area) => area.extent(insert),
            None => self.insert_extent(insert),
        }
    }

    /// What a reference clipped by `clip` shows of its block's box
    /// (mitcad#5314), in the reference's own coordinates; None without a
    /// clip that cuts, without the block or when the block has nothing
    /// bounded.
    pub fn clip_area(
        &self,
        insert: &Insert,
        clip: Option<&crate::xref::clip::XClip>,
    ) -> Option<crate::xref::clip::ClipArea> {
        let clip = clip.filter(|c| c.cuts())?;
        let block = self.blocks.get(insert.block)?;
        let bounds = block.entities.bounds()?;
        crate::xref::clip::ClipArea::of(clip, bounds, block.base)
    }
}
