// SPDX-License-Identifier: MIT
//! The tables full DXF and DWG support needs beside mitcad#4733's
//! (follow-up of mitcad#4733): multiline styles (`MLINESTYLE`),
//! multileader styles (`MLEADERSTYLE`), table styles (`TABLESTYLE`),
//! groups (`GROUP`) and image definitions (`IMAGEDEF`). DXF keeps them as
//! objects in dictionaries; MitCad keeps them as tables by handle, named
//! as their dictionaries name them, so that entities name them by handle
//! as they name layers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::entity::{Color, LinetypeRef, is_default, is_one, is_true, one, yes};
use crate::handle::Handle;
use crate::raw::Attached;
use crate::tables::{DxfValue, TableEntry};

fn quarter_turn() -> f64 {
    std::f64::consts::FRAC_PI_2
}

fn is_quarter_turn(v: &f64) -> bool {
    *v == std::f64::consts::FRAC_PI_2
}

fn two_u8() -> u8 {
    2
}

fn is_two_u8(v: &u8) -> bool {
    *v == 2
}

fn one_u8() -> u8 {
    1
}

fn is_one_u8(v: &u8) -> bool {
    *v == 1
}

macro_rules! table_entry {
    ($t:ty) => {
        impl TableEntry for $t {
            fn handle(&self) -> Handle {
                self.handle
            }

            fn name(&self) -> &str {
                &self.name
            }
        }
    };
}

// --- MLINESTYLE --------------------------------------------------------------------

/// A multiline style: the lines of a multiline and its caps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MLineStyle {
    /// DXF 5.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// DXF 3.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// DXF 70: 1 filled, 2 miters shown, 16, 32 and 64 the start's square
    /// cap, inner arcs and round cap, 256, 512 and 1024 the end's.
    #[serde(default, skip_serializing_if = "is_default")]
    pub flags: u16,
    /// DXF 62 and 420: the fill's colour.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill_color: Color,
    /// DXF 51: the start caps' angle, radians.
    #[serde(default = "quarter_turn", skip_serializing_if = "is_quarter_turn")]
    pub start_angle: f64,
    /// DXF 52: the end caps' angle, radians.
    #[serde(default = "quarter_turn", skip_serializing_if = "is_quarter_turn")]
    pub end_angle: f64,
    /// DXF 71 and the groups after it: its lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<MLineElement>,
    #[serde(flatten)]
    pub attached: Attached,
}

/// A line of a multiline style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MLineElement {
    /// DXF 49: its offset from the multiline's vertices.
    pub offset: f64,
    /// DXF 62.
    #[serde(default, skip_serializing_if = "is_default")]
    pub color: Color,
    /// DXF 6.
    #[serde(default, skip_serializing_if = "is_default")]
    pub linetype: LinetypeRef,
}

table_entry!(MLineStyle);

// --- MLEADERSTYLE ------------------------------------------------------------------

/// A multileader style: the variables a multileader draws with, by their
/// DXF groups; other groups a file brings are kept in `extra`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MLeaderStyle {
    /// DXF 5.
    pub handle: Handle,
    /// The name its dictionary gives it.
    pub name: String,
    /// DXF 3.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// DXF 170: 1 a block, 2 a multiline text.
    #[serde(default = "two_u8", skip_serializing_if = "is_two_u8")]
    pub content_type: u8,
    /// DXF 173: 0 no lines, 1 straight lines, 2 a spline.
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub leader_type: u8,
    /// DXF 290.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub landing: bool,
    /// DXF 42.
    #[serde(default, skip_serializing_if = "is_default")]
    pub landing_gap: f64,
    /// DXF 291.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub dogleg: bool,
    /// DXF 43.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dogleg_length: f64,
    /// DXF 341: the arrows' block; None for the closed filled arrow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<Handle>,
    /// DXF 44.
    #[serde(default, skip_serializing_if = "is_default")]
    pub arrow_size: f64,
    /// DXF 342: its texts' style's entry; none when 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_style: Option<Handle>,
    /// DXF 45.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text_height: f64,
    /// DXF 343: the block it points from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Handle>,
    /// DXF 142: its overall scale.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    /// Other groups, by group code.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<u16, DxfValue>,
    #[serde(flatten)]
    pub attached: Attached,
}

table_entry!(MLeaderStyle);

// --- TABLESTYLE --------------------------------------------------------------------

/// A table style: margins, flow and the cell styles of its data, header
/// and title rows; other groups a file brings are kept in `extra`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableStyle {
    /// DXF 5.
    pub handle: Handle,
    /// The name its dictionary gives it.
    pub name: String,
    /// DXF 3.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// DXF 70: 0 the rows flow down, 1 up.
    #[serde(default, skip_serializing_if = "is_default")]
    pub flow: u8,
    /// DXF 71.
    #[serde(default, skip_serializing_if = "is_default")]
    pub flags: u16,
    /// DXF 40: the cells' margin left and right.
    #[serde(default, skip_serializing_if = "is_default")]
    pub horizontal_margin: f64,
    /// DXF 41: the cells' margin above and below.
    #[serde(default, skip_serializing_if = "is_default")]
    pub vertical_margin: f64,
    /// DXF 280: without a title row.
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_title: bool,
    /// DXF 281: without a header row.
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_header: bool,
    /// The data, header and title rows' cells (DXF 7 and the groups after
    /// each), in DXF's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<TableCellStyle>,
    /// Other groups, by group code.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<u16, DxfValue>,
    #[serde(flatten)]
    pub attached: Attached,
}

/// How the cells of a row kind are written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableCellStyle {
    /// DXF 7: the text style's entry.
    pub text_style: Handle,
    /// DXF 140.
    pub text_height: f64,
    /// DXF 170: as a multiline text's attachment, 1 to 9.
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub alignment: u8,
    /// DXF 62.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text_color: Color,
    /// DXF 63.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill_color: Color,
    /// DXF 283: the fill is shown.
    #[serde(default, skip_serializing_if = "is_default")]
    pub filled: bool,
}

table_entry!(TableStyle);

// --- GROUP -------------------------------------------------------------------------

/// A group: entities selected together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// DXF 5.
    pub handle: Handle,
    /// The name the groups' dictionary gives it (`*A1`, … for one without
    /// a name of its own).
    pub name: String,
    /// DXF 300.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// DXF 70: it has no name of its own.
    #[serde(default, skip_serializing_if = "is_default")]
    pub unnamed: bool,
    /// DXF 71: picking one of its entities selects all of them.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub selectable: bool,
    /// DXF 340: its entities, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Handle>,
    #[serde(flatten)]
    pub attached: Attached,
}

table_entry!(Group);

// --- IMAGEDEF ----------------------------------------------------------------------

/// An image definition: the file of the images that name it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageDef {
    /// DXF 5.
    pub handle: Handle,
    /// The name the images' dictionary gives it.
    pub name: String,
    /// DXF 1: the image file's path as the drawing names it.
    pub path: String,
    /// DXF 10: its size in pixels.
    pub pixels: [f64; 2],
    /// DXF 11: the size of one pixel.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pixel_size: [f64; 2],
    /// DXF 280: the file was found and read.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub loaded: bool,
    /// DXF 281: the unit of its resolution, 0 none, 2 centimetres, 5
    /// inches.
    #[serde(default, skip_serializing_if = "is_default")]
    pub resolution_units: u8,
    /// Where MitCad last found its file (mitcad#5219): an absolute path on
    /// this computer, for the views to paint it from; saved with the
    /// drawing, not written to DXF.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub found: String,
    #[serde(flatten)]
    pub attached: Attached,
}

table_entry!(ImageDef);

// --- PDFDEFINITION (mitcad#5219) -------------------------------------------------------

fn first_page() -> String {
    "1".to_string()
}

fn is_first_page(page: &str) -> bool {
    page == "1"
}

/// A PDF underlay's definition: a page of a PDF file, which the underlays
/// that name it draw, with that page as MitCad read it from the file
/// (its paths and layers; saved with the drawing, not written to DXF).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfDef {
    /// DXF 5.
    pub handle: Handle,
    /// The name the definitions' dictionary gives it (the file's name and
    /// its page, `plans - 1`).
    pub name: String,
    /// DXF 1: the PDF file's path as the drawing names it.
    pub path: String,
    /// DXF 2: the page, by its number from 1.
    #[serde(default = "first_page", skip_serializing_if = "is_first_page")]
    pub page: String,
    /// The page as it was read; empty until its file was read.
    #[serde(default, skip_serializing_if = "crate::underlay::PdfPage::is_empty")]
    pub content: crate::underlay::PdfPage,
    #[serde(flatten)]
    pub attached: Attached,
}

table_entry!(PdfDef);
