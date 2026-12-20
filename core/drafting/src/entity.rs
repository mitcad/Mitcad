// SPDX-License-Identifier: MIT
//! The drafting entities (mitcad#4733): lines, polylines with bulges and
//! widths, circles, arcs, ellipses and elliptical arcs, splines, points,
//! construction lines, rays, texts, multiline texts, hatches, dimensions,
//! leaders, block references and wipeouts, with the properties every
//! entity has (layer, color, line type, line weight, line type scale,
//! transparency), each of which may be by layer or by block.
//!
//! The form is DXF's: each entity is a DXF entity type (`"type": "LINE"`)
//! and each field one DXF group (named in its comment), so the DXF and DWG
//! readers and writers map them one to one (mitcad#4736, mitcad#4748).
//! The shape follows CADCraft's entity model (`crates/doc`,
//! third_party/cadcraft/README.md), written anew on `mitcad-geom2d`.
//! Where MitCad differs from DXF:
//!
//! - lengths are in the drawing's unit (mitcad#4900: its header's unit,
//!   as a file has them; a sheet's paper space in paper millimeters) and
//!   angles radians, counter-clockwise, where DXF writes degrees;
//! - an entity names its layer, line type, text style, dimension style and
//!   block by the handle of the table entry, not by its name, so that
//!   renaming one changes the table only and never walks the entities;
//! - points are 2D: a drafting space is a plane (elevation and extrusion
//!   direction are the readers' to resolve).
//!
//! The kinds full DXF and DWG support adds (attribute definitions,
//! multileaders, tables, solids, traces, images, multilines, regions,
//! tolerances, arc length dimensions, viewports) are in [`crate::kinds`];
//! an entity MitCad does not read is kept as the file has it
//! ([`EntityKind::Unknown`], [`crate::raw`]).

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::{P2, add, scale, sub};

use crate::annotation::Annotative;
use crate::handle::Handle;
use crate::kinds::{
    ArcDimension, AttDef, Image, MLeader, MLine, PdfUnderlay, Region, Solid, TableEntity,
    Tolerance, Viewport,
};
use crate::raw::{Attached, RawEntity, RawGroup};
use crate::rect::Rect;
use crate::text::frame::{Columns, Mask, SpacingStyle};

pub(crate) fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

pub(crate) fn is_one(v: &f64) -> bool {
    *v == 1.0
}

pub(crate) fn is_true(v: &bool) -> bool {
    *v
}

pub(crate) fn one() -> f64 {
    1.0
}

pub(crate) fn yes() -> bool {
    true
}

fn tau() -> f64 {
    std::f64::consts::TAU
}

fn is_tau(v: &f64) -> bool {
    *v == std::f64::consts::TAU
}

fn one_u32() -> u32 {
    1
}

fn is_one_u32(v: &u32) -> bool {
    *v == 1
}

fn unit_scale() -> [f64; 2] {
    [1.0, 1.0]
}

fn is_unit_scale(v: &[f64; 2]) -> bool {
    *v == [1.0, 1.0]
}

fn top_left() -> u8 {
    1
}

fn is_top_left(v: &u8) -> bool {
    *v == 1
}

// --- Properties --------------------------------------------------------------

/// A color (DXF 62, and 420 for a true color): by layer, by block, one
/// of the 255 indexed colors or red, green and blue. Saved as DXF's
/// index (256 by layer, 0 by block) or as `"#rrggbb"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "ColorForm", try_from = "ColorForm")]
pub enum Color {
    #[default]
    ByLayer,
    ByBlock,
    /// An indexed color, 1 to 255.
    Index(u8),
    Rgb([u8; 3]),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ColorForm {
    Index(u16),
    Rgb(String),
}

impl From<Color> for ColorForm {
    fn from(c: Color) -> Self {
        match c {
            Color::ByLayer => ColorForm::Index(256),
            Color::ByBlock => ColorForm::Index(0),
            Color::Index(i) => ColorForm::Index(u16::from(i)),
            Color::Rgb([r, g, b]) => ColorForm::Rgb(format!("#{r:02x}{g:02x}{b:02x}")),
        }
    }
}

impl TryFrom<ColorForm> for Color {
    type Error = String;

    fn try_from(form: ColorForm) -> Result<Self, String> {
        match form {
            ColorForm::Index(0) => Ok(Color::ByBlock),
            ColorForm::Index(256) => Ok(Color::ByLayer),
            ColorForm::Index(i) => u8::try_from(i)
                .map(Color::Index)
                .map_err(|_| format!("{i} is not a color index (0 to 256)")),
            ColorForm::Rgb(text) => {
                let digits = text.strip_prefix('#').unwrap_or("");
                let channel = |k: usize| {
                    digits
                        .get(2 * k..2 * k + 2)
                        .and_then(|d| u8::from_str_radix(d, 16).ok())
                };
                match (digits.len(), channel(0), channel(1), channel(2)) {
                    (6, Some(r), Some(g), Some(b)) => Ok(Color::Rgb([r, g, b])),
                    _ => Err(format!("“{text}” is not a color (#rrggbb)")),
                }
            }
        }
    }
}

/// A line weight (DXF 370): by layer (-1), by block (-2), the drawing's
/// default (-3) or one of the 24 standard weights in hundredths of a
/// millimeter ([`STANDARD_LINEWEIGHTS`], mitcad#4900); any other value is
/// refused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "i16", try_from = "i16")]
pub enum Lineweight {
    #[default]
    ByLayer,
    ByBlock,
    Default,
    Hundredths(u16),
}

/// The line weights of the sheets' ISO 128 narrow, wide and extra wide
/// lines (`ISO_128_LINE_WIDTHS` of the drawings: 0.18, 0.35 and 0.7 mm),
/// in hundredths of a millimeter.
pub const ISO_128_LINEWEIGHTS: [u16; 3] = [18, 35, 70];

/// The 24 standard line weights, hundredths of a millimeter (DXF 370).
pub const STANDARD_LINEWEIGHTS: [u16; 24] = [
    0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200,
    211,
];

impl Lineweight {
    /// The weight in millimeters when it is one of its own.
    pub fn mm(self) -> Option<f64> {
        match self {
            Lineweight::Hundredths(h) => Some(f64::from(h) / 100.0),
            _ => None,
        }
    }

    /// A DXF 370 value as a file has it: the special values and the
    /// standard weights as they are, any other weight from 0 to 211 the
    /// nearest standard one (the thinner of two as near); None out of
    /// range.
    pub fn from_dxf(value: i64) -> Option<Lineweight> {
        match value {
            -1 => Some(Lineweight::ByLayer),
            -2 => Some(Lineweight::ByBlock),
            -3 => Some(Lineweight::Default),
            0..=211 => {
                let nearest = STANDARD_LINEWEIGHTS
                    .iter()
                    .copied()
                    .min_by_key(|w| (i64::from(*w) - value).abs())?;
                Some(Lineweight::Hundredths(nearest))
            }
            _ => None,
        }
    }
}

impl From<Lineweight> for i16 {
    fn from(w: Lineweight) -> i16 {
        match w {
            Lineweight::ByLayer => -1,
            Lineweight::ByBlock => -2,
            Lineweight::Default => -3,
            Lineweight::Hundredths(h) => h.min(211) as i16,
        }
    }
}

impl TryFrom<i16> for Lineweight {
    type Error = String;

    fn try_from(v: i16) -> Result<Self, String> {
        match v {
            -1 => Ok(Lineweight::ByLayer),
            -2 => Ok(Lineweight::ByBlock),
            -3 => Ok(Lineweight::Default),
            0..=211 if STANDARD_LINEWEIGHTS.contains(&(v as u16)) => {
                Ok(Lineweight::Hundredths(v as u16))
            }
            _ => Err(format!(
                "{v} is not a line weight: -1 by layer, -2 by block, -3 the default or a \
                 standard weight in hundredths of a millimeter (0, 5, 9, 13, 15, 18, 20, 25, \
                 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211)"
            )),
        }
    }
}

/// A transparency (DXF 440): by layer, by block or an alpha value (255
/// opaque, 0 clear), as DXF keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transparency {
    #[default]
    ByLayer,
    ByBlock,
    Alpha(u8),
}

/// A line type (DXF 6): by layer, by block or the line type table's entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinetypeRef {
    #[default]
    ByLayer,
    ByBlock,
    Handle(Handle),
}

/// A plot style name (DXF 380, and 390 for an object's own): by layer,
/// by block, the plot style dictionary's default or the plot style name
/// object (a raw object of the drawing) by handle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlotStyleRef {
    #[default]
    ByLayer,
    ByBlock,
    Default,
    Handle(Handle),
}

/// What every entity has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Common {
    /// DXF 8: the layer's table entry.
    pub layer: Handle,
    /// DXF 62 and 420.
    #[serde(default, skip_serializing_if = "is_default")]
    pub color: Color,
    /// DXF 6.
    #[serde(default, skip_serializing_if = "is_default")]
    pub linetype: LinetypeRef,
    /// DXF 370.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lineweight: Lineweight,
    /// DXF 48.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub linetype_scale: f64,
    /// DXF 440.
    #[serde(default, skip_serializing_if = "is_default")]
    pub transparency: Transparency,
    /// DXF 60 (1 when invisible).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    /// DXF 380 and 390: its plot style name.
    #[serde(default, skip_serializing_if = "is_default")]
    pub plot_style: PlotStyleRef,
    /// Its extension dictionary, reactors and other applications'
    /// extended data, as the file has them.
    #[serde(flatten)]
    pub attached: Attached,
    /// An annotative object's scales, a representation each
    /// (mitcad#4901, [`crate::annotation`]); None for an object that is
    /// not annotative. Saved, left out when None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotative: Option<Box<Annotative>>,
    /// A block reference's clip boundary (mitcad#5215,
    /// [`crate::xref::clip`]), in its block's coordinates; None for any
    /// other entity and a reference that is not clipped. Saved, left out
    /// when None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xclip: Option<Box<crate::xref::clip::XClip>>,
}

impl Common {
    /// On a layer, every other property by layer.
    pub fn on(layer: Handle) -> Common {
        Common {
            layer,
            color: Color::ByLayer,
            linetype: LinetypeRef::ByLayer,
            lineweight: Lineweight::ByLayer,
            linetype_scale: 1.0,
            transparency: Transparency::ByLayer,
            visible: true,
            plot_style: PlotStyleRef::ByLayer,
            attached: Attached::default(),
            annotative: None,
            xclip: None,
        }
    }
}

// --- Entities -----------------------------------------------------------------

/// An entity of a drafting space or a block: its handle, its common
/// properties and what it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    /// DXF 5.
    pub handle: Handle,
    #[serde(flatten)]
    pub common: Common,
    #[serde(flatten)]
    pub kind: EntityKind,
    /// Not DXF's: what a text's box takes from its text style
    /// (mitcad#5015), kept so that the spatial index needs no text style
    /// table, as a block reference keeps its extent; set by
    /// [`crate::Drafting::place`]. None measures the text in the sheets'
    /// font, a multiline text upright at width factor 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_face: Option<Box<TextFace>>,
    /// Not DXF's: the constraints that hold it (mitcad#4753), so that an
    /// edit finds them without walking the drawing's constraints
    /// ([`crate::constraint`]). A copy keeps the list; a constraint counts
    /// only when it does hold the entity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constrained_by: Vec<Handle>,
    /// Not DXF's: what a clipped block reference shows of its block's box
    /// (mitcad#5314), kept so that a pick, a window and a crossing need no
    /// block table, as its extent is; set by [`crate::Drafting::place`].
    /// None for any other entity and a reference not clipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_area: Option<Box<crate::xref::clip::ClipArea>>,
}

/// What a text's box takes from its text style (mitcad#5015): the
/// style's font and big font (DXF 3 and 4), whose widths the shared font
/// library gives when they are shape fonts, and the width factor and
/// oblique angle a multiline text (or a multileader's text) is drawn
/// with. A single-line text keeps its own width factor and oblique angle
/// in its fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextFace {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub big_font: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub width_factor: f64,
    /// Radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub oblique: f64,
}

impl Entity {
    pub fn new(handle: Handle, common: Common, kind: EntityKind) -> Entity {
        Entity {
            handle,
            common,
            kind,
            text_face: None,
            constrained_by: Vec::new(),
            clip_area: None,
        }
    }

    /// Adds the handles of what it owns besides itself: a block
    /// reference's attributes, the records that follow an unknown entity.
    pub fn push_owned_handles(&self, out: &mut Vec<Handle>) {
        let owned: Vec<Handle> = match &self.kind {
            EntityKind::Insert(i) => i.attributes.iter().map(|a| a.handle).collect(),
            EntityKind::Unknown(r) => r.followers.iter().map(|f| f.handle).collect(),
            _ => return,
        };
        out.extend(owned.into_iter().filter(|h| !h.is_none()));
    }
}

/// What an entity is: the DXF entity type and its groups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EntityKind {
    #[serde(rename = "LINE")]
    Line(Line),
    /// A lightweight polyline (DXF `LWPOLYLINE`; a 2D `POLYLINE` reads as
    /// one).
    #[serde(rename = "LWPOLYLINE")]
    Polyline(Polyline),
    #[serde(rename = "CIRCLE")]
    Circle(Circle),
    #[serde(rename = "ARC")]
    Arc(Arc),
    /// An ellipse or an elliptical arc.
    #[serde(rename = "ELLIPSE")]
    Ellipse(Ellipse),
    #[serde(rename = "SPLINE")]
    Spline(Spline),
    #[serde(rename = "POINT")]
    Point(Point),
    /// A construction line without end both ways.
    #[serde(rename = "XLINE")]
    XLine(InfiniteLine),
    /// A construction line from a point on.
    #[serde(rename = "RAY")]
    Ray(InfiniteLine),
    #[serde(rename = "TEXT")]
    Text(Text),
    #[serde(rename = "MTEXT")]
    MText(MText),
    #[serde(rename = "HATCH")]
    Hatch(Hatch),
    /// Boxed: the largest kind by far.
    #[serde(rename = "DIMENSION")]
    Dimension(Box<Dimension>),
    #[serde(rename = "LEADER")]
    Leader(Leader),
    /// A block reference.
    #[serde(rename = "INSERT")]
    Insert(Insert),
    #[serde(rename = "WIPEOUT")]
    Wipeout(Wipeout),
    /// An attribute definition of a block.
    #[serde(rename = "ATTDEF")]
    AttDef(Box<AttDef>),
    #[serde(rename = "SOLID")]
    Solid(Solid),
    #[serde(rename = "TRACE")]
    Trace(Solid),
    /// A raster image.
    #[serde(rename = "IMAGE")]
    Image(Box<Image>),
    /// A multiline.
    #[serde(rename = "MLINE")]
    MLine(MLine),
    /// A region, its body as the file has it.
    #[serde(rename = "REGION")]
    Region(Region),
    /// A geometric tolerance.
    #[serde(rename = "TOLERANCE")]
    Tolerance(Tolerance),
    /// An arc length dimension.
    #[serde(rename = "ARC_DIMENSION")]
    ArcDimension(Box<ArcDimension>),
    /// A multileader.
    #[serde(rename = "MULTILEADER")]
    MLeader(Box<MLeader>),
    /// A table.
    #[serde(rename = "ACAD_TABLE")]
    Table(Box<TableEntity>),
    /// A sheet's viewport (paper space only).
    #[serde(rename = "VIEWPORT")]
    Viewport(Box<Viewport>),
    /// A PDF page placed as an underlay (mitcad#5219).
    #[serde(rename = "PDFUNDERLAY")]
    PdfUnderlay(Box<PdfUnderlay>),
    /// An entity MitCad does not read, kept as the file has it: drawn by
    /// nothing, saved and written back.
    #[serde(rename = "UNKNOWN")]
    Unknown(RawEntity),
}

impl EntityKind {
    /// The DXF entity type.
    pub fn dxf_type(&self) -> &'static str {
        match self {
            EntityKind::Line(_) => "LINE",
            EntityKind::Polyline(_) => "LWPOLYLINE",
            EntityKind::Circle(_) => "CIRCLE",
            EntityKind::Arc(_) => "ARC",
            EntityKind::Ellipse(_) => "ELLIPSE",
            EntityKind::Spline(_) => "SPLINE",
            EntityKind::Point(_) => "POINT",
            EntityKind::XLine(_) => "XLINE",
            EntityKind::Ray(_) => "RAY",
            EntityKind::Text(_) => "TEXT",
            EntityKind::MText(_) => "MTEXT",
            EntityKind::Hatch(_) => "HATCH",
            EntityKind::Dimension(_) => "DIMENSION",
            EntityKind::Leader(_) => "LEADER",
            EntityKind::Insert(_) => "INSERT",
            EntityKind::Wipeout(_) => "WIPEOUT",
            EntityKind::AttDef(_) => "ATTDEF",
            EntityKind::Solid(_) => "SOLID",
            EntityKind::Trace(_) => "TRACE",
            EntityKind::Image(_) => "IMAGE",
            EntityKind::MLine(_) => "MLINE",
            EntityKind::Region(_) => "REGION",
            EntityKind::Tolerance(_) => "TOLERANCE",
            EntityKind::ArcDimension(_) => "ARC_DIMENSION",
            EntityKind::MLeader(_) => "MULTILEADER",
            EntityKind::Table(_) => "ACAD_TABLE",
            EntityKind::Viewport(_) => "VIEWPORT",
            EntityKind::PdfUnderlay(_) => "PDFUNDERLAY",
            EntityKind::Unknown(_) => "UNKNOWN",
        }
    }

    /// The type a DXF file names it by: [`EntityKind::dxf_type`], or an
    /// unknown entity's own.
    pub fn dxf_name(&self) -> &str {
        match self {
            EntityKind::Unknown(raw) => &raw.dxf_type,
            other => other.dxf_type(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// DXF 10.
    pub start: P2,
    /// DXF 11.
    pub end: P2,
}

/// A vertex of a polyline or of a hatch's polyline boundary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    /// DXF 10.
    pub at: P2,
    /// DXF 42: the tangent of a quarter of the included angle of the arc
    /// to the next vertex, positive counter-clockwise; 0 for a straight
    /// segment.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bulge: f64,
    /// DXF 40.
    #[serde(default, skip_serializing_if = "is_default")]
    pub start_width: f64,
    /// DXF 41.
    #[serde(default, skip_serializing_if = "is_default")]
    pub end_width: f64,
}

impl Vertex {
    pub fn at(at: P2) -> Vertex {
        Vertex {
            at,
            bulge: 0.0,
            start_width: 0.0,
            end_width: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polyline {
    pub vertices: Vec<Vertex>,
    /// DXF 70, bit 1.
    #[serde(default, skip_serializing_if = "is_default")]
    pub closed: bool,
    /// DXF 43: one width for every segment (the vertices' widths when 0).
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: f64,
    /// DXF 70, bit 128: its line type's pattern runs on over the vertices
    /// as one (Edit Polyline's Ltype gen, mitcad#5221); off, the pattern
    /// starts again at each vertex.
    #[serde(default, skip_serializing_if = "is_default")]
    pub linetype_gen: bool,
    /// What Edit Polyline's Fit, Spline and Tangent keep (mitcad#5221): a
    /// fitted polyline's frame and its vertices' tangents. None for a
    /// polyline without them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<Box<PolylineCurve>>,
}

/// How a polyline's vertices were fitted to its frame (DXF 70 bits 2 and
/// 4, and 75 of a heavy `POLYLINE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolylineFit {
    /// Arcs through the frame's vertices, two to a frame segment, tangent
    /// where they meet (DXF 70 bit 2).
    Curve,
    /// A quadratic B-spline with the frame's vertices as its control
    /// points (DXF 70 bit 4, 75 = 5).
    Quadratic,
    /// A cubic B-spline (DXF 70 bit 4, 75 = 6).
    Cubic,
}

/// A polyline's frame and tangents (mitcad#5221): what its fitted vertices
/// were made from, so that Decurve gives the frame back and an edit of the
/// frame fits it again; written to DXF as a heavy `POLYLINE` (curve-fit
/// and spline-fit flags, frame and fit vertices).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PolylineCurve {
    /// How its vertices were fitted; None when they were not (only
    /// tangents are kept).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<PolylineFit>,
    /// The frame of a fitted polyline: a curve fit's vertices the arcs run
    /// through, a spline's control points, with their bulges and widths as
    /// they were before the fit. Empty when not fitted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frame: Vec<Vertex>,
    /// DXF 50 of a vertex with 70 bit 2: the direction a curve fit leaves
    /// a vertex in (radians), by the index of the frame's vertex (the
    /// polyline's own when not fitted); None where it has none. Empty when
    /// no vertex has one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tangents: Vec<Option<f64>>,
}

impl Polyline {
    /// A polyline of these vertices without a constant width, a frame or
    /// tangents, its line type's pattern starting at each vertex.
    pub fn new(vertices: Vec<Vertex>, closed: bool) -> Polyline {
        Polyline {
            vertices,
            closed,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Circle {
    /// DXF 10.
    pub center: P2,
    /// DXF 40.
    pub radius: f64,
}

/// An arc counter-clockwise from its start angle to its end angle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arc {
    /// DXF 10.
    pub center: P2,
    /// DXF 40.
    pub radius: f64,
    /// DXF 50, radians.
    pub start_angle: f64,
    /// DXF 51, radians.
    pub end_angle: f64,
}

/// An ellipse, or an elliptical arc counter-clockwise from its start
/// parameter to its end parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ellipse {
    /// DXF 10.
    pub center: P2,
    /// DXF 11: the end of the major axis from the center.
    pub major_axis: P2,
    /// DXF 40: the minor axis over the major one.
    pub ratio: f64,
    /// DXF 41: 0 for a whole ellipse.
    #[serde(default, skip_serializing_if = "is_default")]
    pub start: f64,
    /// DXF 42: 2π for a whole ellipse.
    #[serde(default = "tau", skip_serializing_if = "is_tau")]
    pub end: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spline {
    /// DXF 71.
    pub degree: u32,
    /// DXF 40.
    pub knots: Vec<f64>,
    /// DXF 10.
    pub control: Vec<P2>,
    /// DXF 41: empty when every weight is 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weights: Vec<f64>,
    /// DXF 11: the fit points the spline was drawn through, if any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fit: Vec<P2>,
    /// DXF 70, bit 1.
    #[serde(default, skip_serializing_if = "is_default")]
    pub closed: bool,
    /// DXF 70, bit 2.
    #[serde(default, skip_serializing_if = "is_default")]
    pub periodic: bool,
    /// DXF 12: the direction a spline through fit points starts in (a
    /// unit vector), when one was given (Edit Spline's Tangents,
    /// mitcad#5220); None for a start free of bend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_tangent: Option<P2>,
    /// DXF 13: the direction it ends in, likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_tangent: Option<P2>,
    /// DXF 44: how far the spline may pass from its fit points (0: through
    /// them).
    #[serde(default, skip_serializing_if = "is_default")]
    pub fit_tolerance: f64,
    /// The fit points where the spline has a corner (Edit Spline's Kink,
    /// mitcad#5220), by their indices, ascending. DXF keeps no such list:
    /// the reader finds them by the knots that make the corners
    /// ([`crate::spline_edit::kinks_of`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinks: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// DXF 10.
    pub at: P2,
    /// DXF 50: the angle of the point's symbol.
    #[serde(default, skip_serializing_if = "is_default")]
    pub angle: f64,
}

/// A construction line or a ray.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InfiniteLine {
    /// DXF 10.
    pub base: P2,
    /// DXF 11: a unit vector.
    pub direction: P2,
}

/// A single-line text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    /// DXF 10: the first alignment point (the start of the baseline).
    pub at: P2,
    /// DXF 11: the second alignment point, for an alignment other than
    /// left on the baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_at: Option<P2>,
    /// DXF 40.
    pub height: f64,
    /// DXF 1.
    pub text: String,
    /// DXF 50, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    /// DXF 41.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub width_factor: f64,
    /// DXF 51, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub oblique: f64,
    /// DXF 7: the text style's entry.
    pub style: Handle,
    /// DXF 72: 0 left, 1 center, 2 right, 3 aligned, 4 middle, 5 fit.
    #[serde(default, skip_serializing_if = "is_default")]
    pub halign: u8,
    /// DXF 73: 0 baseline, 1 bottom, 2 middle, 3 top.
    #[serde(default, skip_serializing_if = "is_default")]
    pub valign: u8,
    /// DXF 71: 2 backwards, 4 upside down.
    #[serde(default, skip_serializing_if = "is_default")]
    pub flags: u8,
}

/// A multiline text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MText {
    /// DXF 10.
    pub at: P2,
    /// DXF 40: the height of its letters.
    pub height: f64,
    /// DXF 41: the width its lines wrap at; 0 for no wrapping.
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: f64,
    /// DXF 71: where `at` is on the text, 1 top left to 9 bottom right,
    /// row by row.
    #[serde(default = "top_left", skip_serializing_if = "is_top_left")]
    pub attachment: u8,
    /// DXF 50, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    /// DXF 7.
    pub style: Handle,
    /// DXF 1 and 3: the text with its formatting codes (`\P` a new
    /// paragraph).
    pub text: String,
    /// DXF 44.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub line_spacing: f64,
    /// DXF 73: at least (the default) or exactly its line spacing
    /// (mitcad#5222).
    #[serde(default, skip_serializing_if = "is_default")]
    pub spacing_style: SpacingStyle,
    /// DXF 46: the height of its box, each column's; 0 for as tall as its
    /// lines (mitcad#5222).
    #[serde(default, skip_serializing_if = "is_default")]
    pub defined_height: f64,
    /// DXF 90, 63, 421 and 45: its background mask (mitcad#5222).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Box<Mask>>,
    /// DXF 75 to 79, 48, 49 and 50: its columns (mitcad#5222).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Box<Columns>>,
}

impl Default for MText {
    /// An empty text at the origin, its box's top left corner there: what
    /// a struct written field by field takes the rest from.
    fn default() -> MText {
        MText {
            at: [0.0, 0.0],
            height: 0.0,
            width: 0.0,
            attachment: 1,
            rotation: 0.0,
            style: Handle::NONE,
            text: String::new(),
            line_spacing: 1.0,
            spacing_style: SpacingStyle::AtLeast,
            defined_height: 0.0,
            mask: None,
            columns: None,
        }
    }
}

/// A hatch: a pattern or a solid fill inside its boundary loops.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hatch {
    /// DXF 2: the pattern's name (`SOLID` for a solid fill).
    pub pattern: String,
    /// DXF 70.
    #[serde(default, skip_serializing_if = "is_default")]
    pub solid: bool,
    /// DXF 71: the boundary follows its source entities.
    #[serde(default, skip_serializing_if = "is_default")]
    pub associative: bool,
    /// DXF 75: 0 odd parity (islands alternate), 1 outermost only, 2 the
    /// whole area.
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: u8,
    /// DXF 76: 0 user-defined, 1 predefined, 2 custom.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pattern_type: u8,
    /// DXF 52, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub angle: f64,
    /// DXF 41.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    /// DXF 77: a user-defined pattern crossed by its own lines turned a
    /// quarter.
    #[serde(default, skip_serializing_if = "is_default")]
    pub double: bool,
    /// DXF 91 and the loops after it.
    pub loops: Vec<HatchLoop>,
    /// DXF 78 and the pattern lines after it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pattern_lines: Vec<PatternLine>,
    /// DXF 98 and the seed points after it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seeds: Vec<P2>,
    /// DXF 450 to 470: a gradient fill in place of the solid fill
    /// (mitcad#4746; a hatch saved before has none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
}

/// A hatch's gradient fill (DXF 450 to 470, mitcad#4746).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    /// DXF 470: [`GRADIENT_NAMES`].
    pub name: String,
    /// DXF 460, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub angle: f64,
    /// DXF 461: 0 centered, 1 shifted to a side.
    #[serde(default, skip_serializing_if = "is_default")]
    pub shift: f64,
    /// DXF 452: one color, the other a shade or tint of it ([`Gradient::tint`]).
    #[serde(default, skip_serializing_if = "is_default")]
    pub one_color: bool,
    /// DXF 462: of one color, 0 dark to 1 light.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tint: f64,
    /// DXF 463 with 63 and 421: its colors, from the first to the last.
    pub colors: Vec<Color>,
}

/// The gradient fills' names (DXF 470).
pub const GRADIENT_NAMES: [&str; 9] = [
    "LINEAR",
    "CYLINDER",
    "INVCYLINDER",
    "SPHERICAL",
    "INVSPHERICAL",
    "HEMISPHERICAL",
    "INVHEMISPHERICAL",
    "CURVED",
    "INVCURVED",
];

/// A boundary loop of a hatch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HatchLoop {
    /// DXF 92: 1 external, 2 polyline, 4 derived, 16 outermost.
    #[serde(default, skip_serializing_if = "is_default")]
    pub flags: u32,
    pub boundary: Boundary,
    /// DXF 97 and 330: the entities the loop was made from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Handle>,
}

/// A loop's boundary: a polyline or a list of edges.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "snake_case")]
pub enum Boundary {
    Polyline {
        /// DXF 10 and 42 (no widths).
        vertices: Vec<Vertex>,
        /// DXF 73.
        closed: bool,
    },
    Edges {
        edges: Vec<HatchEdge>,
    },
}

/// An edge of a hatch's boundary loop (DXF 72: 1 line, 2 arc, 3
/// elliptical arc, 4 spline).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "edge", rename_all = "snake_case")]
pub enum HatchEdge {
    Line {
        start: P2,
        end: P2,
    },
    Arc {
        center: P2,
        radius: f64,
        start_angle: f64,
        end_angle: f64,
        /// DXF 73.
        ccw: bool,
    },
    Ellipse {
        center: P2,
        major_axis: P2,
        ratio: f64,
        start: f64,
        end: f64,
        ccw: bool,
    },
    Spline {
        degree: u32,
        knots: Vec<f64>,
        control: Vec<P2>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        weights: Vec<f64>,
    },
}

/// A line family of a hatch pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatternLine {
    /// DXF 53, radians.
    pub angle: f64,
    /// DXF 43 and 44.
    pub base: P2,
    /// DXF 45 and 46.
    pub offset: P2,
    /// DXF 49: dashes positive, gaps negative, dots 0.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dashes: Vec<f64>,
}

/// What a dimension measures (DXF 70, its lowest three bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimKind {
    /// 0: rotated, horizontal or vertical.
    Linear,
    /// 1.
    Aligned,
    /// 2: between two lines.
    Angular,
    /// 3.
    Diameter,
    /// 4.
    Radius,
    /// 5: by three points.
    Angular3Point,
    /// 6.
    Ordinate,
}

/// A dimension. Its points are DXF's, whose meaning depends on the kind:
/// for a linear or aligned dimension 13 and 14 are where the extension
/// lines start and 10 is on the dimension line; for a diameter or radius
/// 15 is on the curve; for an angular one 13, 14, 15 and 10 are the lines'
/// ends and 16 is on the arc; for an ordinate one 13 is the feature and 14
/// the end of the leader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dimension {
    pub kind: DimKind,
    /// DXF 10.
    pub definition: P2,
    /// DXF 11: the middle of the text.
    pub text_at: P2,
    /// DXF 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p13: Option<P2>,
    /// DXF 14.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p14: Option<P2>,
    /// DXF 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p15: Option<P2>,
    /// DXF 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p16: Option<P2>,
    /// DXF 50: the dimension line's angle of a linear dimension, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    /// DXF 52: the extension lines' angle when oblique, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub oblique: f64,
    /// DXF 53, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text_rotation: f64,
    /// DXF 1: the text written instead of the measurement (`<>` stands for
    /// it); empty for the measurement alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// DXF 3: the dimension style's entry.
    pub style: Handle,
    /// DXF 2: the block of its drawn lines, when a file brought one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Handle>,
    /// DXF 42: the measurement as last drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measurement: Option<f64>,
    /// DXF 40: the leader's length of a diameter or radius dimension.
    #[serde(default, skip_serializing_if = "is_default")]
    pub leader_length: f64,
    /// DXF 70, bit 64: an ordinate dimension of the x coordinate.
    #[serde(default, skip_serializing_if = "is_default")]
    pub ordinate_x: bool,
    /// DXF 70, bit 128: the text was moved from its own place.
    #[serde(default, skip_serializing_if = "is_default")]
    pub text_moved: bool,
    /// Its other groups as the file has them (mitcad#4745): the text's
    /// attachment and line spacing (71, 72, 41), the horizontal direction
    /// (51), the clone's insertion point (12), the version (280).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<RawGroup>,
    /// The entities its points are tied to (mitcad#4745): it follows them
    /// when they are edited ([`crate::dimension::follow`]). Empty for a
    /// dimension that is not associative.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<DimLink>,
}

/// A dimension's point tied to an entity (mitcad#4745): which point (by
/// its DXF group), which entity and where on it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DimLink {
    /// The point's DXF group: 10, 13, 14, 15 or 16.
    pub point: u8,
    pub entity: Handle,
    pub at: LinkAt,
}

/// Where on an entity a dimension's point is tied (mitcad#4745).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkAt {
    /// A line's, an arc's or an open polyline's start.
    Start,
    /// Its end.
    End,
    /// A line's or an arc's middle.
    Middle,
    /// A circle's or an arc's center.
    Center,
    /// A polyline's vertex.
    Vertex(u32),
    /// The middle of a polyline's segment, by its index (the segment from
    /// that vertex on; mitcad#5346).
    SegmentMiddle(u32),
    /// A circle's or an arc's point at this angle (radians) from its
    /// center: it keeps the angle when the radius changes.
    OnCurve(f64),
    /// A point's, a text's or a block reference's own point.
    Insertion,
    /// The center of a polyline's arc segment, by the segment's index
    /// (mitcad#5350).
    SegmentCenter(u32),
    /// A polyline's arc segment's point at this angle (radians) from the
    /// arc's center, by the segment's index: it keeps the angle when the
    /// arc's radius changes (mitcad#5350).
    SegmentOnCurve(u32, f64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leader {
    /// DXF 10.
    pub vertices: Vec<P2>,
    /// DXF 71.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub arrow: bool,
    /// DXF 72: a spline through the vertices instead of straight lines.
    #[serde(default, skip_serializing_if = "is_default")]
    pub spline: bool,
    /// DXF 3: the dimension style's entry.
    pub style: Handle,
    /// DXF 340: the text or block it points from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<Handle>,
    /// DXF 75.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hookline: bool,
    /// Its other groups as the file has them (mitcad#4744): its text's
    /// size, the hookline's direction, its offsets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<RawGroup>,
}

/// A block reference, or a rectangular array of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Insert {
    /// DXF 2: the block's entry (its block record).
    pub block: Handle,
    /// DXF 10.
    pub at: P2,
    /// DXF 41 and 42.
    #[serde(default = "unit_scale", skip_serializing_if = "is_unit_scale")]
    pub scale: [f64; 2],
    /// DXF 50, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    /// DXF 70.
    #[serde(default = "one_u32", skip_serializing_if = "is_one_u32")]
    pub columns: u32,
    /// DXF 71.
    #[serde(default = "one_u32", skip_serializing_if = "is_one_u32")]
    pub rows: u32,
    /// DXF 44.
    #[serde(default, skip_serializing_if = "is_default")]
    pub column_spacing: f64,
    /// DXF 45.
    #[serde(default, skip_serializing_if = "is_default")]
    pub row_spacing: f64,
    /// The `ATTRIB`s that follow it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attributes: Vec<Attrib>,
    /// Not DXF's: the rectangle the block's entities take placed here, kept
    /// so that the spatial index needs no block table
    /// ([`crate::tables::Tables::insert_extent`]); None until worked out,
    /// when the reference is found at its base point only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<Rect>,
}

/// An attribute's value on a block reference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attrib {
    /// DXF 5.
    pub handle: Handle,
    /// DXF 2.
    pub tag: String,
    /// DXF 1.
    pub text: String,
    /// DXF 10.
    pub at: P2,
    /// DXF 40.
    pub height: f64,
    /// DXF 50, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    /// DXF 7.
    pub style: Handle,
    /// DXF 70, bit 1.
    #[serde(default, skip_serializing_if = "is_default")]
    pub invisible: bool,
}

/// An area that hides what is drawn under it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wipeout {
    /// DXF 14 (with 10, 11 and 12 placing them): the boundary's corners in
    /// the drawing's coordinates.
    pub boundary: Vec<P2>,
    /// DXF 10, 11 and 12 (times 13's pixels): the frame it is placed in,
    /// kept when it is not the box of its boundary along the drawing's
    /// axes (turned, or larger as a file has it; mitcad#5316); None for
    /// that box ([`Wipeout::frame`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<WipeoutFrame>,
    /// DXF 280: it hides what is inside its boundary (on) or the whole of
    /// its frame (off; mitcad#5316).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub clipping: bool,
}

/// The frame a wipeout is placed in, as a file places its image of one
/// pixel: a corner and its two sides.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WipeoutFrame {
    /// DXF 10: the corner its sides start from.
    pub at: P2,
    /// DXF 11 times the pixels of 13: its side along its rows.
    pub u: P2,
    /// DXF 12 times the pixels of 13: its side up its columns.
    pub v: P2,
}

impl WipeoutFrame {
    /// Its four corners, from `at` along `u` first.
    pub fn corners(&self) -> [P2; 4] {
        let far = add(add(self.at, self.u), self.v);
        [self.at, add(self.at, self.u), far, add(self.at, self.v)]
    }

    /// Its turn: the direction of its side `u` (radians).
    pub fn rotation(&self) -> f64 {
        self.u[1].atan2(self.u[0])
    }

    /// The length of its side `u`: its scale, as the frame of an image of
    /// one pixel.
    pub fn width(&self) -> f64 {
        self.u[0].hypot(self.u[1])
    }

    /// A point in the frame's own coordinates: 0 to 1 along `u` and `v`
    /// inside it; None for a frame of no area.
    pub fn local(&self, p: P2) -> Option<P2> {
        let det = self.u[0] * self.v[1] - self.u[1] * self.v[0];
        let size = self.width() * self.v[0].hypot(self.v[1]);
        if !(det.is_finite() && size.is_finite()) || det.abs() <= size * 1e-12 {
            return None;
        }
        let d = sub(p, self.at);
        Some([
            (d[0] * self.v[1] - d[1] * self.v[0]) / det,
            (self.u[0] * d[1] - self.u[1] * d[0]) / det,
        ])
    }

    /// The frame mapped by an affine map (a move, turn, scale or mirror).
    pub fn mapped(&self, f: &dyn Fn(P2) -> P2) -> WipeoutFrame {
        let at = f(self.at);
        WipeoutFrame {
            at,
            u: sub(f(add(self.at, self.u)), at),
            v: sub(f(add(self.at, self.v)), at),
        }
    }

    /// Whether two frames are the same but for rounding.
    fn same(&self, other: &WipeoutFrame) -> bool {
        let values = |f: &WipeoutFrame| [f.at[0], f.at[1], f.u[0], f.u[1], f.v[0], f.v[1]];
        let (a, b) = (values(self), values(other));
        let size = a.iter().chain(&b).fold(1.0f64, |m, x| m.max(x.abs()));
        a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= size * 1e-9)
    }
}

impl Wipeout {
    /// A wipeout of this boundary, hiding what is inside it, its frame
    /// the boundary's box.
    pub fn new(boundary: Vec<P2>) -> Wipeout {
        Wipeout {
            boundary,
            frame: None,
            clipping: true,
        }
    }

    /// The box of a boundary along the drawing's axes as a frame; a side
    /// of no length is taken as 1 long.
    pub fn box_frame(boundary: &[P2]) -> WipeoutFrame {
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in boundary {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        if !(min[0].is_finite() && max[0].is_finite() && min[1].is_finite() && max[1].is_finite()) {
            min = [0.0, 0.0];
            max = [1.0, 1.0];
        }
        let side = |k: usize| {
            if max[k] > min[k] {
                max[k] - min[k]
            } else {
                1.0
            }
        };
        WipeoutFrame {
            at: min,
            u: [side(0), 0.0],
            v: [0.0, side(1)],
        }
    }

    /// Its frame: the one it keeps, else its boundary's box.
    pub fn frame(&self) -> WipeoutFrame {
        self.frame
            .unwrap_or_else(|| Wipeout::box_frame(&self.boundary))
    }

    /// Keeps `frame` as its frame, none when it is its boundary's box.
    pub fn set_frame(&mut self, frame: WipeoutFrame) {
        let boxed = Wipeout::box_frame(&self.boundary);
        self.frame = (!frame.same(&boxed)).then_some(frame);
    }

    /// What it hides: its boundary while clipped, else its frame's
    /// corners.
    pub fn hidden(&self) -> Vec<P2> {
        if self.clipping {
            self.boundary.clone()
        } else {
            self.frame().corners().to_vec()
        }
    }

    /// Maps its boundary and its frame by an affine map (a move, turn,
    /// scale or mirror): a turned frame is kept turned.
    pub fn map(&mut self, f: &dyn Fn(P2) -> P2) {
        let frame = self.frame().mapped(f);
        for p in &mut self.boundary {
            *p = f(*p);
        }
        self.set_frame(frame);
    }

    /// Fits its kept frame to its boundary again along the frame's own
    /// sides, after points of the boundary moved one by one (a grip, a
    /// stretch); a frame of its box needs none.
    pub fn refit_frame(&mut self) {
        let Some(frame) = self.frame else {
            return;
        };
        let local: Option<Vec<P2>> = self.boundary.iter().map(|p| frame.local(*p)).collect();
        let Some(local) = local.filter(|l| !l.is_empty()) else {
            self.frame = None;
            return;
        };
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &local {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        if max[0] <= min[0] || max[1] <= min[1] {
            self.frame = None;
            return;
        }
        let at = add(
            add(frame.at, scale(frame.u, min[0])),
            scale(frame.v, min[1]),
        );
        self.set_frame(WipeoutFrame {
            at,
            u: scale(frame.u, max[0] - min[0]),
            v: scale(frame.v, max[1] - min[1]),
        });
    }
}
