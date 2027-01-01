// SPDX-License-Identifier: MIT
//! Drawings kept in the design (mitcad#707): what a drawing stores. A
//! drawing lives in the Drawings folder of the root or of a component
//! (`component`) and holds sheets; a sheet holds views, each placed on it
//! with its scale, style and label. Only the definition is kept: the lines
//! are projected from the model whenever the drawing is asked for, so the
//! drawing follows the model.
//!
//! Lengths of the model are millimetres in the coordinates of the
//! drawing's component (the design's for the root); a view's coordinates
//! are those of [`crate::drawing::ViewSpec`]: the plane through the
//! component's origin at right angles to the view's direction. Lengths on
//! the sheet are millimetres of paper from its lower left corner.
//!
//! The kinds of view:
//! - a **base view** looks along a standard direction (front, top, ...,
//!   an isometric one) or a given one, at the drawing's subject: the whole
//!   design (or component), one occurrence, or chosen bodies;
//! - a **projected view** looks at its parent's subject from one side of
//!   the parent (where it sits on the sheet, after the sheet's projection
//!   method), or from a corner (an isometric view);
//! - a **section view** cuts its parent's subject with a plane through a
//!   line drawn on the parent, seen along the plane's normal;
//! - a **detail view** shows a circle of its parent at a larger scale.
//!
//! Any view can be shortened by breaks: bands of its plane taken out and
//! the rest moved together. A projected view in line with its parent can
//! take the parent's breaks across the axis both share (mitcad#4712,
//! [`DrawingView::inherit_breaks`]).

use std::fmt;
use std::str::FromStr;

use mitcad_drafting::{Handle, Rect};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::annotate_def::{
    AnnotationColor, PenPattern, PenWidth, SheetNote, SketchItem, ViewAnnotation, ViewPick,
};
pub use super::drafting_def::DrawingDrafting;
use super::elsewhere::zone_reference;
pub use super::local_boundary::BoundaryShape;
use super::local_boundary::{self, BOUNDARY_JOIN};
pub use super::review_def::SubjectScope;
pub use super::section_path::{SectionPath, SectionPathKind};
use super::shared::{Shared, SharedSheet};
use super::template_def::{Revision, SheetTemplate};
use super::view_sketch_def::ViewSketch;
use super::{
    BoundarySide, LocalCut, Orientation, P2, Projection, SheetSize, ViewSpec, boundary_outline,
    cross, dot, polygon_contains, section_axes, unit,
};
use crate::datum::Vec3;
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::topo::{EdgeName, FaceName};

/// A drawing, written `D<n>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DrawingUid(pub u32);

impl fmt::Display for DrawingUid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "D{}", self.0)
    }
}

impl FromStr for DrawingUid {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        text.trim()
            .strip_prefix('D')
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            .and_then(|n| n.parse().ok())
            .map(Self)
            .ok_or_else(|| format!("“{text}” is no drawing id like \"D1\""))
    }
}

impl Serialize for DrawingUid {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for DrawingUid {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn is_root(component: &ComponentUid) -> bool {
    component.is_root()
}

/// A drawing kept in the design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    pub uid: DrawingUid,
    /// Unique among the drawings of its component (`Drawing1`).
    pub name: String,
    /// The component whose Drawings folder holds it; its views are of that
    /// component, in its coordinates. The root's (`C0`) is left out.
    #[serde(default, skip_serializing_if = "is_root")]
    pub component: ComponentUid,
    /// Each held shared (mitcad#4828): a clone of the drawing shares its
    /// sheets, and a command copies only the sheet it changes.
    pub sheets: Vec<SharedSheet>,
    /// Its revision table's rows, the latest last (mitcad#707 phase 4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<Revision>,
    /// When File › Export Drawing laid it out last, as a count over the
    /// design's drawings (1, 2, …; 0: never), so that the dialog offers the
    /// one it laid out last again (mitcad#725).
    #[serde(default, skip_serializing_if = "is_default")]
    pub exported: u32,
    /// The decimals and the letters' height of its dimensions and
    /// annotations without their own (mitcad#729).
    #[serde(default, skip_serializing_if = "is_default")]
    pub defaults: DrawingDefaults,
    /// A cut sheet's material and parts (mitcad#853): the drawing is then
    /// a cut sheet, of one sheet without views, notes, a template or
    /// revisions of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_sheet: Option<super::cut_sheet_def::CutSheet>,
    /// What assembly instructions were made with (mitcad#7285): their
    /// pages ([`DrawingSheet::page`]) follow the design and the exploded
    /// view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<super::instructions_def::Instructions>,
    /// Its 2D drafting (mitcad#4734): its model space and its sheets'
    /// paper spaces ([`DrawingSheet::paper`]), with the layers, line types
    /// and styles they share; none until something is drawn.
    #[serde(default, skip_serializing_if = "DrawingDrafting::is_empty")]
    pub drafting: DrawingDrafting,
}

/// What of a drawing a command changed (mitcad#4731,
/// [`Drawing::changes_from`]): what is checked again before it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawingChanges {
    /// Its name, defaults, cut sheet, revisions or number of sheets.
    pub rest: bool,
    /// Each of its sheets, by place: whether it changed (a sheet beyond the
    /// old drawing's did).
    pub sheets: Vec<bool>,
}

/// What every dimension and annotation of a drawing takes unless it has
/// its own (mitcad#729): its value's decimals (a dimension's `format`),
/// its letters' height (an annotation's, a note's or a text's `height`);
/// and the standard its dimensions follow (mitcad#2047).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingDefaults {
    /// The decimals of dimensions' values; as many as they need, up to
    /// three, when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// The letters' height, paper mm; 3.5 when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_height: Option<f64>,
    /// The standard its dimensions are written to (mitcad#2047): ISO 129-1
    /// when left out, so that drawings made before keep their look.
    #[serde(default, skip_serializing_if = "is_default")]
    pub standard: super::Standard,
    /// The pattern of the center marks and centerlines added by hand
    /// whose own is Auto (mitcad#3466); long dash dotted (a small
    /// circle's cross continuous) when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center_pattern: Option<super::annotate_def::PenPattern>,
    /// How much further every end of the center marks and centerlines
    /// added by hand reaches (mitcad#3466), paper mm, signed, added to
    /// each one's own; 0 (2.5 mm beyond the circle or the line's picks)
    /// when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center_reach: Option<f64>,
    /// How far a section's letter stands behind its arrow on the parent
    /// view's cutting line (mitcad#3466), paper mm; 1.5 when left out.
    /// A letter dragged on the sheet keeps its own offset from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_gap: Option<f64>,
    /// New section views cut only along their line (mitcad#3466, Only
    /// Along the Line), not across the whole plane.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sections_along_line: bool,
    /// Show Dimension Drag Box (mitcad#3466): a dimension dragged on the
    /// sheet shows its whole box as well as itself at its new place.
    #[serde(default, skip_serializing_if = "is_false")]
    pub drag_box: bool,
    /// Decimal Separator (mitcad#4118): the numbers the drawing writes
    /// (dimensions, tolerances, computed table cells, filled values) with
    /// a point or a comma; a point when left out, so that drawings made
    /// before keep their look.
    #[serde(default, skip_serializing_if = "is_default")]
    pub decimal_separator: super::DecimalSeparator,
    /// The step of its grid (mitcad#4137), paper mm; [`GRID_STEP`] when
    /// left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<f64>,
    /// Snap to Grid (mitcad#4137): views placed or dragged snap their
    /// place to the sheet's grid, an annotation on a view to its view's
    /// grid (the same step from the view's place), a text and a table on
    /// the sheet to the sheet's grid; the application asks the
    /// `drawing_snap` query, an Alt held places freely.
    #[serde(default, skip_serializing_if = "is_false")]
    pub snap_grid: bool,
    /// View Label Height (mitcad#4360): the letters' height of every
    /// view's label (`SECTION A-A`, `DETAIL B`) and of the letters its
    /// section lines and detail circles write, paper mm;
    /// [`LABEL_HEIGHT`] when left out, so that drawings made before keep
    /// their look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_height: Option<f64>,
    /// Extension Line Gap (mitcad#4359): how far every extension line of
    /// its dimensions (linear, aligned, ordinate, angular), edge
    /// extensions and datum labels stands off what it starts from, paper
    /// mm; [`EXTENSION_GAP`] when left out, so that drawings made before
    /// keep their look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension_gap: Option<f64>,
    /// Paper Units (mitcad#4580): the length unit (`mm`, `in`, ...) its
    /// Drawing settings' paper lengths (Text Height, Center Line Reach,
    /// Extension Line Gap, Section Letter Gap, View Label Height, Grid) are
    /// shown and typed in, on every sheet of the drawing. Only how the
    /// application shows them: they are kept in paper mm all the same, and
    /// nothing the drawing draws, prints or exports changes. Left out, the
    /// shown sheet's own Units, the design's when that has none. Kept as
    /// the unit's symbol; an unknown one is refused when read.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "paper_units_symbol"
    )]
    pub paper_units: Option<crate::expr::LengthUnit>,
    /// Line Widths (mitcad#4683): the widths of its narrow, wide and extra
    /// wide lines on every sheet, in print and in its files; ISO 128's when
    /// left out, so that drawings made before keep their look. Its
    /// Standard does not change them.
    #[serde(default, skip_serializing_if = "is_default")]
    pub line_widths: LineWidthSet,
    /// Custom Line Widths' Thin, Thick and Extra Thick Line Width
    /// (mitcad#4683), paper mm; each ISO 128's when left out. Kept while
    /// another set is chosen, and used only by Custom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thin_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thick_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_thick_width: Option<f64>,
    /// Length Display (mitcad#5022): the lengths its dimensions, hole
    /// callouts and tables write on every sheet whose Units are inches or
    /// feet, as decimals of the unit, fractional inches (`122 1/2"`) or
    /// feet and fractional inches (`10' 2 1/2"`); a metric sheet stays
    /// decimal. Decimals when left out, so that drawings made before keep
    /// their look. A dimension's own `format` may choose another.
    #[serde(default, skip_serializing_if = "crate::LengthDisplay::is_decimal")]
    pub length_display: crate::LengthDisplay,
    /// Fraction Precision (mitcad#5022): the denominator its fractions are
    /// rounded to, 2, 4, 8, 16, 32 or 64 (1/2 to 1/64 inch); 64, as the
    /// design's display, when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction_precision: Option<u8>,
    /// New Dimension Color (mitcad#6704): the color a dimension takes when
    /// it is added without one of its own
    /// ([`DrawingDefaults::new_annotation_color`]). Only for new ones: a
    /// dimension there keeps its color when this changes. Left out, new
    /// dimensions are Auto (the sheet's ink), as in drawings made before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimension_color: Option<AnnotationColor>,
    /// Center Dimension Text (mitcad#7441): while Snap to Grid is on, a
    /// linear dimension placed, dragged or re-attached keeps its text in
    /// the middle between its extension lines, and its line's middle goes
    /// to the grid's line across its way out; off, its text goes to the
    /// grid along its line (mitcad#4276).
    #[serde(default, skip_serializing_if = "is_false")]
    pub center_dimension_text: bool,
    /// Alternate Units (mitcad#8119): the unit or fractional display its
    /// linear, aligned, ordinate, radius and diameter dimensions write
    /// their lengths in again after their own, on every sheet, unless one
    /// has a choice of its own ([`DrawingDefaults::alternate_units`]). None
    /// when left out (off), so that drawings made before keep their look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternate_units: Option<crate::DimensionDisplay>,
}

/// A drawing's Line Widths (mitcad#4683): the widths of its narrow, wide
/// and extra wide lines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineWidthSet {
    /// ISO 128's 0.35 series: 0.18, 0.35 and 0.7 mm.
    #[default]
    #[serde(rename = "iso_128")]
    Iso128,
    /// ASME Y14.2's thin and thick lines, 0.3 and 0.6 mm, and an extra
    /// thick one twice the thick one, 1.2 mm: MitCad's own value, as the
    /// standard has no extra-thick width (mitcad#5914).
    #[serde(rename = "asme_y14_2")]
    AsmeY142,
    /// The drawing's own (`thin_width`, `thick_width`,
    /// `extra_thick_width`).
    #[serde(rename = "custom")]
    Custom,
}

/// ISO 128's line widths (mitcad#1112): narrow, wide, extra wide, mm.
pub const ISO_128_LINE_WIDTHS: [f64; 3] = [0.18, 0.35, 0.7];
/// The ASME Y14.2 preset's line widths (mitcad#4683), mm: the standard's
/// thin 0.3 and thick 0.6 mm, and an extra thick line twice the thick one,
/// MitCad's own 1.2 mm, as the standard has no extra-thick width
/// (mitcad#5914).
pub const ASME_Y14_2_LINE_WIDTHS: [f64; 3] = [0.3, 0.6, 1.2];
/// The narrowest and the widest line a drawing's Custom Line Widths take,
/// paper mm (mitcad#4683).
pub const MIN_LINE_WIDTH: f64 = 0.05;
pub const MAX_LINE_WIDTH: f64 = 2.0;

/// A drawing's Paper Units (mitcad#4580) as their symbol in the file.
mod paper_units_symbol {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::expr::LengthUnit;

    pub fn serialize<S: Serializer>(unit: &Option<LengthUnit>, s: S) -> Result<S::Ok, S::Error> {
        match unit {
            Some(unit) => s.serialize_str(unit.symbol()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<LengthUnit>, D::Error> {
        let Some(symbol) = Option::<String>::deserialize(d)? else {
            return Ok(None);
        };
        super::DrawingDefaults::paper_unit(&symbol)
            .map(Some)
            .map_err(serde::de::Error::custom)
    }
}

/// The letters' height of a view's label and of its section and detail
/// letters by default, paper mm (mitcad#4360:
/// [`DrawingDefaults::label_height`]).
pub const LABEL_HEIGHT: f64 = 5.0;
/// The smallest and the largest View Label Height a drawing takes, paper
/// mm (mitcad#4360).
pub const MIN_LABEL_HEIGHT: f64 = 1.8;
pub const MAX_LABEL_HEIGHT: f64 = 20.0;

/// How far an extension line stands off what it starts from by default,
/// paper mm (mitcad#4359: [`DrawingDefaults::extension_gap`]).
pub const EXTENSION_GAP: f64 = 1.0;
/// The widest Extension Line Gap a drawing takes, paper mm (mitcad#4359).
pub const MAX_EXTENSION_GAP: f64 = 10.0;

/// A drawing's grid step by default, paper mm (mitcad#4137).
pub const GRID_STEP: f64 = 5.0;
/// The finest and the coarsest grid step a drawing takes, paper mm
/// (mitcad#4137).
pub const MIN_GRID_STEP: f64 = 0.1;
pub const MAX_GRID_STEP: f64 = 100.0;

/// How far a section's letter stands behind its arrow by default, paper
/// mm (mitcad#3466: [`DrawingDefaults::letter_gap`]).
pub const LETTER_GAP: f64 = 1.5;
/// How far a section line runs on past the cut at each end to its arrow
/// by default, paper mm: where [`DrawingView::arrow_offsets`] are measured
/// from (mitcad#3954).
pub const ARROW_REACH: f64 = 6.0;
/// The most a drawing's center reach and letter gap take, paper mm
/// (mitcad#3466).
pub const MAX_DEFAULT_REACH: f64 = 100.0;

impl DrawingDefaults {
    /// The color a new annotation of this kind starts with when none is
    /// given (mitcad#6704): a dimension's (linear, angle, radius, diameter,
    /// ordinate) is the drawing's New Dimension Color; every other kind, a
    /// hole callout too, is Auto.
    pub fn new_annotation_color(
        &self,
        kind: super::annotate_def::AnnotationType,
    ) -> Option<AnnotationColor> {
        self.dimension_color.filter(|_| kind.is_dimension())
    }

    /// How far a section's letter stands behind its arrow (mitcad#3466).
    pub fn letter_gap(&self) -> f64 {
        self.letter_gap.unwrap_or(LETTER_GAP)
    }

    /// The letters' height of its views' labels and of their section and
    /// detail letters (mitcad#4360).
    pub fn label_height(&self) -> f64 {
        self.label_height.unwrap_or(LABEL_HEIGHT)
    }

    /// How far its extension lines stand off what they start from
    /// (mitcad#4359), paper mm.
    pub fn extension_gap(&self) -> f64 {
        self.extension_gap.unwrap_or(EXTENSION_GAP)
    }

    /// The letters' height of an item whose own is `own`.
    pub fn text(&self, own: Option<f64>) -> f64 {
        own.or(self.text_height)
            .unwrap_or(super::annotate_def::DIMENSION_TEXT)
    }

    /// The length unit of a Paper Units symbol (mitcad#4580: `mm`, `in`,
    /// ..., as a sheet's `units` takes them); refused in words when it is
    /// none.
    pub fn paper_unit(symbol: &str) -> Result<crate::expr::LengthUnit, String> {
        crate::expr::LengthUnit::ALL
            .into_iter()
            .find(|u| u.symbol() == symbol)
            .ok_or_else(|| format!("unknown length unit “{symbol}”"))
    }

    /// The widths of its narrow, wide and extra wide lines, paper mm
    /// (mitcad#4683): its Line Widths' set, or its Custom widths (each
    /// ISO 128's where it has none).
    pub fn line_widths(&self) -> [f64; 3] {
        match self.line_widths {
            LineWidthSet::Iso128 => ISO_128_LINE_WIDTHS,
            LineWidthSet::AsmeY142 => ASME_Y14_2_LINE_WIDTHS,
            LineWidthSet::Custom => [
                self.thin_width.unwrap_or(ISO_128_LINE_WIDTHS[0]),
                self.thick_width.unwrap_or(ISO_128_LINE_WIDTHS[1]),
                self.extra_thick_width.unwrap_or(ISO_128_LINE_WIDTHS[2]),
            ],
        }
    }

    /// Its grid's step, paper mm (mitcad#4137).
    pub fn grid_step(&self) -> f64 {
        self.grid.unwrap_or(GRID_STEP)
    }

    /// The step places snap to while its Snap to Grid is on (mitcad#4137);
    /// None while it is off.
    pub fn snapping_grid(&self) -> Option<f64> {
        self.snap_grid.then(|| self.grid_step())
    }

    /// The step a linear dimension's line snaps to with its text kept in
    /// the middle (mitcad#7441): while Snap to Grid and Center Dimension
    /// Text are both on.
    pub fn centering_grid(&self) -> Option<f64> {
        self.snapping_grid().filter(|_| self.center_dimension_text)
    }

    /// The denominator its fractions are rounded to (mitcad#5022): its
    /// Fraction Precision, 1/64 inch when left out.
    pub fn fraction_precision(&self) -> u8 {
        self.fraction_precision
            .unwrap_or(crate::DEFAULT_FRACTION_PRECISION)
    }

    /// The alternate units of a dimension with this choice of its own
    /// (mitcad#8119): its own, Off too, else the drawing's.
    pub fn alternate_units(
        &self,
        own: Option<crate::AlternateUnits>,
    ) -> Option<crate::AlternateUnits> {
        own.or_else(|| self.alternate_units.map(crate::AlternateUnits::In))
    }

    fn check(&self) -> Result<(), String> {
        // Its alternate units (mitcad#8119).
        if let Some(display) = self.alternate_units {
            crate::check_alternate_units(display)?;
        }
        // Its Fraction Precision (mitcad#5022).
        if let Some(precision) = self.fraction_precision {
            crate::check_fraction_precision(precision)?;
        }
        // Its grid's step (mitcad#4137).
        if let Some(step) = self.grid
            && !(step.is_finite() && (MIN_GRID_STEP..=MAX_GRID_STEP).contains(&step))
        {
            return Err(format!(
                "a drawing's grid step is {MIN_GRID_STEP} to {MAX_GRID_STEP} mm"
            ));
        }
        if let Some(decimals) = self.decimals
            && decimals > crate::document::MAX_DECIMALS
        {
            return Err(format!(
                "a dimension shows at most {} decimals",
                crate::document::MAX_DECIMALS
            ));
        }
        if let Some(height) = self.text_height {
            super::annotate_def::check_height(height)?;
        }
        // The center lines' reach and the letters' gap (mitcad#3466).
        if let Some(reach) = self.center_reach
            && !(reach.is_finite() && reach.abs() <= MAX_DEFAULT_REACH)
        {
            return Err(format!(
                "the center lines' extra reach is at most {MAX_DEFAULT_REACH} mm either way"
            ));
        }
        if let Some(gap) = self.letter_gap
            && !(gap.is_finite() && (0.0..=MAX_DEFAULT_REACH).contains(&gap))
        {
            return Err(format!(
                "a section letter's gap from its arrow is 0 to {MAX_DEFAULT_REACH} mm"
            ));
        }
        // Its views' labels' height (mitcad#4360).
        if let Some(height) = self.label_height
            && !(height.is_finite() && (MIN_LABEL_HEIGHT..=MAX_LABEL_HEIGHT).contains(&height))
        {
            return Err(format!(
                "a view label's letters are {MIN_LABEL_HEIGHT} to {MAX_LABEL_HEIGHT} mm high"
            ));
        }
        // Its extension lines' gap (mitcad#4359).
        if let Some(gap) = self.extension_gap
            && !(gap.is_finite() && (0.0..=MAX_EXTENSION_GAP).contains(&gap))
        {
            return Err(format!(
                "an extension line's gap is 0 to {MAX_EXTENSION_GAP} mm"
            ));
        }
        // Its Custom Line Widths (mitcad#4683).
        for width in [self.thin_width, self.thick_width, self.extra_thick_width]
            .into_iter()
            .flatten()
        {
            if !(width.is_finite() && (MIN_LINE_WIDTH..=MAX_LINE_WIDTH).contains(&width)) {
                return Err(format!(
                    "a line's width is {MIN_LINE_WIDTH} to {MAX_LINE_WIDTH} mm"
                ));
            }
        }
        Ok(())
    }
}

/// One sheet of a drawing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingSheet {
    /// `Sheet1`, shown on its tab.
    pub name: String,
    #[serde(default)]
    pub size: SheetSize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub orientation: Orientation,
    /// Where projected views go: third angle (a view seen from the right
    /// on the right) or first angle (on the left).
    #[serde(default, skip_serializing_if = "is_default")]
    pub projection: Projection,
    #[serde(default, skip_serializing_if = "TitleBlock::is_empty")]
    pub title_block: TitleBlock,
    /// Its frame, title block and revision table: a copy of the template
    /// chosen (mitcad#707 phase 4); the simple title block when left out.
    /// The title block's fields above fill the template's `{title}`,
    /// `{number}`, `{author}` and `{date}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<SheetTemplate>,
    /// The length unit of its values (`mm`, `in`, ...); the design's when
    /// left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<String>,
    /// The scale chosen for the sheet itself (mitcad#8198): what its first
    /// base view starts at and what an empty sheet's title block says; None
    /// where none was chosen, and the first base view fits the sheet. On a
    /// sheet with views it follows the view that gives the sheet's scale
    /// ([`DrawingSheet::settle_sheet_scale`]), so the sheet keeps its last
    /// scale when its views go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen_scale: Option<SheetScale>,
    /// The automatic annotations of File › Export Drawing.
    #[serde(default, skip_serializing_if = "Annotations::is_none")]
    pub annotations: Annotations,
    /// In the order they were made: a view's parent comes before it, unless
    /// it is on another sheet (mitcad#6961).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<DrawingView>,
    /// Text notes on the sheet, without a leader (mitcad#707 phase 2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<SheetNote>,
    /// Lines, arcs, texts and hatches drawn on the sheet, outside the model
    /// (mitcad#729), as files written before mitcad#4734 kept them: moved
    /// into the sheet's paper space when the drawing is read or given
    /// ([`Drawing::upgrade_drafting`]), so empty everywhere else; read and
    /// written through [`Drawing::sheet_sketch`] and its siblings.
    #[serde(rename = "sketch", default, skip_serializing_if = "Vec::is_empty")]
    pub legacy_sketch: Vec<SketchItem>,
    /// The key of its paper space in the drawing's drafting (mitcad#4734):
    /// `P1`, `P2`, …, given when something is first drawn on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    /// The hatching chosen for bodies and occurrences in its section,
    /// detail and broken views (mitcad#3135): a direction, a spacing, or
    /// not sectioned; the same in every view of the sheet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hatches: Vec<super::hatch_def::HatchChoice>,
    /// Views of linked designs' own drawings placed on the sheet
    /// (mitcad#3661): each drawn from its design's file as it is now, at its
    /// own place and scale; their ids are of the drawing's views' kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked: Vec<LinkedView>,
    /// Dimensions, center marks and centerlines of the lines, arcs and
    /// circles drawn on the sheet (mitcad#5553), each picking them by
    /// their ids: they follow what they measure when it is edited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawn_annotations: Vec<super::drawn_def::DrawnAnnotation>,
    /// Leaders and offsets between what its views show (mitcad#5816):
    /// each end on a design view's model, on the drafting a model space
    /// view shows, or on the sheet; an offset moves its second end's view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<super::view_link_def::ViewLink>,
    /// Its inspection balloons, fiducials and inspection tables
    /// (mitcad#6963): the items are numbered over the whole drawing.
    #[serde(
        default,
        skip_serializing_if = "super::inspection_def::SheetInspection::is_empty"
    )]
    pub inspection: super::inspection_def::SheetInspection,
    /// Its tables of the design's parameters (mitcad#8220).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameter_tables: Vec<super::parameter_table_def::SheetParameterTable>,
    /// What of it the program made as a page of assembly instructions
    /// (mitcad#7285); None for every other sheet, one the user added to
    /// the instructions too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<super::instructions_def::InstructionPage>,
    /// The views of the drawing's other sheets it shows something of
    /// (mitcad#6961): those its own are made from and those made from its
    /// own. Worked out from the drawing ([`Drawing::link_sheets`]), not
    /// written to the design file.
    #[serde(skip)]
    pub elsewhere: Vec<super::elsewhere::ViewElsewhere>,
}

/// A scale chosen for a sheet (mitcad#8198).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetScale {
    pub scale: f64,
    /// As an architectural scale (`3/4" = 1'-0"`) when it was chosen as
    /// one, as [`DrawingView::scale_notation`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notation: Option<String>,
}

impl SheetScale {
    /// Its architectural notation while that reads as its scale.
    fn read_notation(&self) -> Option<String> {
        let (read, text) = super::parse_architectural_scale(self.notation.as_deref()?)?;
        ((read - self.scale).abs() <= 1e-9 * read.max(self.scale)).then_some(text)
    }

    /// As the drawing writes it: its notation, else its ratio.
    pub fn text(&self) -> String {
        self.read_notation()
            .unwrap_or_else(|| super::scale_text(self.scale))
    }
}

/// The fields of a sheet's title block. Left out: the title is the
/// design's or the component's name, the date today's; without a number
/// the block names the bodies drawn, without an author where the drawing
/// was made.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The drawing number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// YYYY-MM-DD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// The sheet's values of named properties (mitcad#4505: a template's
    /// own properties, filled in in Sheet…): a field's `{Checked By}`
    /// shows the value kept here, ahead of the template's default and the
    /// component's property of that name. Left out while empty, so that
    /// older designs read and write as before.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub properties: std::collections::BTreeMap<String, String>,
}

impl TitleBlock {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The annotations a sheet works out by itself (File › Export Drawing's
/// choices): the overall sizes of the orthographic views and the
/// diameters of round holes, the hole table, the dimensions of sketches
/// seen square on. Dimensions placed by hand come with the annotation
/// engine (mitcad#702).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Annotations {
    #[serde(default, skip_serializing_if = "is_false")]
    pub dimensions: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hole_table: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sketch_dimensions: bool,
}

impl Annotations {
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// Those of an export's options.
    pub fn of(options: &super::DrawingOptions) -> Self {
        Self {
            dimensions: options.dimensions,
            hole_table: options.hole_table,
            sketch_dimensions: options.sketch_dimensions,
        }
    }
}

/// One view on a sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingView {
    /// Unique in the drawing, from 1.
    pub id: u32,
    pub kind: ViewKind,
    /// Where the view's anchor lies on the sheet (mm): the component's
    /// origin as the view sees it, a detail's centre.
    pub place: P2,
    /// Sheet millimetres per model millimetre. Left out, a projected or
    /// section view takes its parent's, a detail view twice its parent's,
    /// a base view 1:1. With `sheet_scale` the sheet's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// Its scale as an architectural scale (mitcad#5022), when it was
    /// chosen or typed so: `5/8" = 1'-0"`, written in its label and the
    /// title block in place of `1:19.2`. Kept only while it reads as its
    /// own `scale`; a ratio chosen after it writes the ratio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_notation: Option<String>,
    /// Left out, a view other than a base view takes its parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<ViewStyle>,
    /// Written under the view; a section's (`SECTION A-A`) and a detail's
    /// (`DETAIL B (2:1)`) when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How far its label is moved from its place under the view, sheet mm
    /// (mitcad#1909: dragged): it moves with the view; none, under the
    /// middle of its box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_offset: Option<P2>,
    /// A section view's two letters on its parent's cutting line moved by
    /// hand (mitcad#3466): each one's offset from its place behind its own
    /// arrow, sheet mm, the first at the line's start and the second at
    /// its end. Zero: behind its arrow, as always. A detail view's letter
    /// beside its circle on its parent (mitcad#4635): the first, its offset
    /// from its place up and right of the circle, the second zero. Neither
    /// a section's nor a detail's: both zero.
    #[serde(default, skip_serializing_if = "no_letter_offsets")]
    pub letter_offsets: [P2; 2],
    /// A section view's two arrows on its parent's cutting line moved by
    /// hand (mitcad#3954): how far each stands from its place
    /// ([`ARROW_REACH`] past the cut) along its own end leg, sheet mm, away
    /// from the view positive, the first at the line's start; its letter
    /// follows it. Not a section's: both zero. The cut stays as it is.
    #[serde(default, skip_serializing_if = "no_arrow_offsets")]
    pub arrow_offsets: [f64; 2],
    /// What a base view (or a section without a parent) shows; the whole
    /// design (or component) when left out, which only a design file
    /// written before mitcad#1293 has: such a view is pinned to the bodies
    /// it shows when the design is opened. Other views show their parent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Subject>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<ViewBreak>,
    /// Its local sections (mitcad#3519): in-place cuts within a closed
    /// boundary drawn on it, each to its depth; a base, projected or auxiliary
    /// view's only. Its details show them; the views projected from it do not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_sections: Vec<LocalSection>,
    /// A projected or section view stays in line with its parent when
    /// either moves.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub aligned: bool,
    /// Centre marks on the circles it sees end on and centrelines on the
    /// round faces it sees from the side, worked out from the model
    /// (mitcad#707 phase 2; on for views added by hand).
    #[serde(default, skip_serializing_if = "is_false")]
    pub center_marks: bool,
    /// The dimensions of the sketches it sees square on, retrieved from
    /// the model.
    #[serde(default, skip_serializing_if = "is_false")]
    pub retrieved_dimensions: bool,
    /// The model's annotations whose plane it sees square on (a hole
    /// callout where it sees its hole end on), retrieved from the model
    /// (mitcad#1406): dimensions, notes, datum labels, feature control
    /// frames and hole callouts, each drawn in one view of its sheet.
    #[serde(default, skip_serializing_if = "is_false")]
    pub model_annotations: bool,
    /// Its dimensions, centre marks, notes and symbols, in the order they
    /// were added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<ViewAnnotation>,
    /// How far it is turned on the sheet in its own plane, degrees
    /// counter-clockwise (mitcad#729): its x axis turned the other way
    /// about the direction it looks along, so that the views from it,
    /// its annotations and what is drawn in it turn with it. A detail
    /// turns with its parent.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// Lines, arcs and texts drawn in it, outside the model (mitcad#729),
    /// in its coordinates: they move, scale and turn with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketch: Vec<SketchItem>,
    /// The widths and patterns chosen in it for the lines of a projected
    /// edge, of a body or of the bodies an occurrence places (mitcad#1546):
    /// its own, not its parent's or its children's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<LineStyle>,
    /// The explode view (by name, mitcad#2113) a base view shows its
    /// subject in: the parts at their explode places and the trail lines
    /// as thin phantom lines. Other views show their base view's. Left
    /// out, the design as assembled; an explode view that is gone is drawn
    /// assembled with a warning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explode: Option<String>,
    /// One step of its explode view alone (mitcad#7285), by the step's
    /// identity: what is in place before it in the assembly instructions'
    /// order, the explode view's last step first, and what it adds at the
    /// step's exploded place; what comes later is not shown. Left out,
    /// every step done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explode_step_id: Option<u32>,
    /// Hidden on the sheet (mitcad#2620): kept with everything in it and
    /// every link to it, but not drawn, picked, exported or printed;
    /// shown again as it was. What it carries goes with it (its label,
    /// annotations, centre marks, lines drawn in it, and the section lines
    /// and detail circles of the views from it); the views from it stay
    /// drawn, as they show their own projection.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// What its recorded bodies stand for (mitcad#3649): the whole
    /// component as it was when the view was placed or updated, so that it
    /// can say when it is out of date, or bodies chosen one by one. None
    /// for a view of an occurrence or a Flat Pattern, and for a view of a
    /// design file written before it (its Shows edited or Update from
    /// Model gives it one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<SubjectScope>,
    /// Whose coordinates a base view's direction is taken in (mitcad#3661):
    /// the drawing's component's (`assembly`, what a view without it has),
    /// or, for a view of one occurrence, that occurrence's own
    /// (`component`), so that how the assembly places it changes nothing of
    /// the view. Other views take their base view's.
    #[serde(default, skip_serializing_if = "is_default")]
    pub frame: ViewFrame,
    /// Its own style's Hidden Edges was turned on while it was isometric
    /// (mitcad#4116), when isometric views began to draw their hidden
    /// edges: only then does an isometric view draw them
    /// ([`DrawingSheet::style`]). One of a design file written before,
    /// whose Hidden Edges drew nothing, is read with it off, so that its
    /// sheet looks as it did. Written only where it is set.
    #[serde(default, skip_serializing_if = "is_false")]
    pub isometric_hidden_lines: bool,
    /// Inherit Break (mitcad#4712): a projected view in line with its
    /// parent beside, above or below it takes the parent's breaks across
    /// the sheet axis both share, with their gaps, as they are now
    /// ([`DrawingSheet::breaks`]): so the two views stay in line when the
    /// parent's breaks are added, edited or removed. Its own breaks are
    /// then those along the other axis. On for such a view added since;
    /// off for a view of a design file written before, and where it was
    /// turned off. Does nothing while the view is not in line with its
    /// parent (turned on its own, moved off its line, from a corner).
    #[serde(default, skip_serializing_if = "is_false")]
    pub inherit_breaks: bool,
    /// Its threads drawn by convention, ISO 6410 (mitcad#4690: *Show
    /// Thread Symbols*); off, it draws them as their faces' edges show
    /// them: a cosmetic thread's bore or shaft with its own outline, a
    /// modelled thread's projected geometry. Its own, not its parent's or
    /// its children's ([`DrawingSheet::thread_symbols_at_start`] gives a
    /// new view's). On in a design file written before, so that its
    /// sheets look as they did; written only where it is off.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub thread_symbols: bool,
    /// Hidden Edges and Tangent Edges chosen in it for single bodies or
    /// for the bodies an occurrence places (mitcad#5158, the Shows list's
    /// Hidden and Tangent columns): each wins over its style's switch for
    /// what it names ([`DrawingSheet::body_lines`]). Its own, used where
    /// its style is its own; a view that takes its parent's style takes
    /// these with it ([`DrawingSheet::body_edges`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body_edges: Vec<BodyEdges>,
    /// Its parametric sketches (mitcad#5811, [`ViewSketch`]): true-size
    /// sketches in its plane, with constraints and dimensions, drawn with
    /// the view; its own, not its parent's or its children's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketches: Vec<ViewSketch>,
    /// Its automatic centre marks and centrelines hidden one by one
    /// (mitcad#5933), each by the model's name of the circle or the round
    /// face it is drawn on, so that it stays hidden when the model
    /// changes; kept while Center Marks is off. Its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_marks: Vec<HiddenMark>,
    /// A model space view's number (mitcad#6105): what it is named by,
    /// Model Space View N, counted over the drawing's model space views
    /// alone and kept while other views come and go. Given by the document
    /// ([`Drawing::upgrade_drafting`]), so a view made or pasted has none
    /// yet; None for every other view, which its `id` names. Commands and
    /// queries take the `id` of this one too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_space_number: Option<u32>,
    /// The bodies and occurrences it alone does not draw (mitcad#6258,
    /// [`HiddenPlacement`]): a layer over its base view's subject, not its
    /// parent's or its children's. What they place is not drawn, picked,
    /// exported or printed in it, stays in its Bill of Materials and is
    /// never missing. Does nothing in a view of a Flat Pattern or of the
    /// model space ([`DrawingSheet::hides_placements`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_placements: Vec<HiddenPlacement>,
    /// Show Zone in Label (mitcad#6959), of a section or a detail view: its
    /// label also says on which sheet and in which zone its line's middle
    /// or its circle's center is on its parent view, `DETAIL A (4:1)
    /// (SHEET 1 A2)`, worked out whenever the sheet is drawn; nothing while
    /// the frame of the parent's sheet has no zones. That sheet may be
    /// another than its own (mitcad#7114). Written only where it is on.
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_zone: bool,
    /// At the sheet's scale (mitcad#6965): it follows the scale of the
    /// sheet's title-scale view ([`DrawingSheet::title_scale_view`]) and
    /// changes with it. Its `scale` (a model space viewport's in its
    /// subject) is then the sheet's as it was last settled
    /// ([`DrawingSheet::settle_sheet_scale`]): what it keeps as a scale of
    /// its own when it becomes the title-scale view itself. Does nothing in
    /// a revolved cross-section, which is at its parent's scale.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sheet_scale: bool,
    /// Whether it counts as looking along a given direction
    /// ([`DrawingSheet::along_a_given_direction`]) whatever its kind says:
    /// kept by a conversion between a base and a projected view
    /// (mitcad#6966, `convert_view_def.rs`), so that its dimensions stay
    /// what they were. Written only by a conversion that would change it,
    /// None for every other view and once its direction or side is edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given_direction: Option<bool>,
}

impl DrawingView {
    /// Whether it hides `body` placed at `path` (mitcad#6258): the body
    /// there itself, or an occurrence that places it.
    pub fn hides(&self, body: BodyUid, path: &[OccurrenceUid]) -> bool {
        self.hidden_placements.iter().any(|h| h.covers(body, path))
    }

    /// Whether it hides a body as a subject records it (mitcad#6258): one
    /// recorded without an occurrence, wherever it is placed, by any entry
    /// of that body.
    pub fn hides_recorded(&self, recorded: &SubjectBody) -> bool {
        match &recorded.occurrence {
            Some(at) => self.hides(recorded.body, &at.0),
            None => self
                .hidden_placements
                .iter()
                .any(|h| h.body == Some(recorded.body)),
        }
    }

    /// Hides `target` in it (mitcad#6258); whether that changed anything.
    /// An occurrence takes the place of what is hidden within it, and what
    /// is hidden already is not named twice.
    pub fn hide_placement(&mut self, target: &HiddenPlacement) -> bool {
        if self.hidden_placements.iter().any(|h| h.holds(target)) {
            return false;
        }
        self.hidden_placements.retain(|h| !target.holds(h));
        self.hidden_placements.push(target.clone());
        true
    }

    /// Shows `target` in it again (mitcad#6258), an occurrence with what
    /// is hidden within it; whether that changed anything.
    pub fn show_placement(&mut self, target: &HiddenPlacement) -> bool {
        let before = self.hidden_placements.len();
        self.hidden_placements.retain(|h| !target.holds(h));
        self.hidden_placements.len() != before
    }
}

/// What a view alone does not draw (mitcad#6258): one body (`body`, where
/// `occurrence` places it, as a [`LineStyle`]'s), or an occurrence
/// (`occurrence` alone) with everything it places, bodies added later too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenPlacement {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
}

impl HiddenPlacement {
    /// The occurrence path it names, empty for none.
    pub fn path(&self) -> &[OccurrenceUid] {
        self.occurrence.as_ref().map_or(&[], |p| p.0.as_slice())
    }

    /// Whether it hides `body` placed at `path`.
    pub fn covers(&self, body: BodyUid, path: &[OccurrenceUid]) -> bool {
        match self.body {
            Some(own) => own == body && self.path() == path,
            None => !self.path().is_empty() && path.starts_with(self.path()),
        }
    }

    /// Whether what `other` hides is hidden by this one too.
    pub fn holds(&self, other: &Self) -> bool {
        match (self.body, other.body) {
            (None, _) => !self.path().is_empty() && other.path().starts_with(self.path()),
            (own, theirs) => own == theirs && self.path() == other.path(),
        }
    }

    /// What it names for agents: `the body F2.b0 in O1`, `the occurrence
    /// O1`.
    pub fn target_text(&self) -> String {
        let at = self.occurrence.as_ref().filter(|p| !p.is_empty());
        match (&self.body, at) {
            (Some(body), Some(p)) => format!("the body {body} in {p}"),
            (Some(body), None) => format!("the body {body}"),
            (None, Some(p)) => format!("the occurrence {p}"),
            (None, None) => "nothing".to_owned(),
        }
    }

    /// What it names in plain words, for a person: `that body`, `that
    /// component`.
    pub fn target_words(&self) -> &'static str {
        if self.body.is_some() {
            "that body"
        } else {
            "that component"
        }
    }

    /// Why it cannot be kept, if it cannot: it names nothing.
    pub fn check(&self) -> Result<(), String> {
        if self.body.is_none() && self.path().is_empty() {
            return Err("what a view hides is a body or an occurrence".to_owned());
        }
        Ok(())
    }
}

/// An automatic centre mark or centreline a view does not draw
/// (mitcad#5933): a centre mark by an edge of the circle it marks, a
/// centreline by a round face whose axis it runs along, of `body` where
/// `occurrence` places it (as a [`LineStyle`]'s). A centre mark is hidden
/// when any circle it marks is named (concentric circles share one mark),
/// a centreline when any round face along it is named (the faces of a
/// stepped shaft share one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenMark {
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgeName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceName>,
}

impl HiddenMark {
    /// The occurrence path it names, empty for none.
    pub fn path(&self) -> &[OccurrenceUid] {
        self.occurrence.as_ref().map_or(&[], |p| p.0.as_slice())
    }

    /// Whether it names the circle edge `edge` of `body` placed at `path`.
    pub fn names_edge(&self, body: BodyUid, path: &[OccurrenceUid], edge: &EdgeName) -> bool {
        self.body == body && self.path() == path && self.edge.as_ref() == Some(edge)
    }

    /// Whether it names the round face `face` of `body` placed at `path`.
    pub fn names_face(&self, body: BodyUid, path: &[OccurrenceUid], face: &FaceName) -> bool {
        self.body == body && self.path() == path && self.face.as_ref() == Some(face)
    }

    /// Why it cannot be kept, if it cannot: it names an edge and a face,
    /// or neither.
    pub fn check(&self) -> Result<(), String> {
        if self.edge.is_some() == self.face.is_some() {
            return Err(
                "a hidden center mark names the edge of its circle or the face of its centerline"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

/// Hidden Edges and Tangent Edges chosen in a view (mitcad#5158) for one
/// body (`body`, where `occurrence` places it, as a [`LineStyle`]'s) or for
/// every body an occurrence places (`occurrence` alone). `hidden` and
/// `tangent`: whether its hidden (tangent) lines are drawn; None, as the
/// view's own switch says. A body's choice wins over its occurrence's, and
/// a deeper occurrence's over the one it lies in ([`BodyEdges::rank`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyEdges {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangent: Option<bool>,
}

impl BodyEdges {
    /// The occurrence path it names, empty for none.
    pub fn path(&self) -> &[OccurrenceUid] {
        self.occurrence.as_ref().map_or(&[], |p| p.0.as_slice())
    }

    /// Whether another names the same body or occurrence.
    pub fn same_target(&self, other: &Self) -> bool {
        self.body == other.body && self.path() == other.path()
    }

    /// Whether it names a body placed at `path`, or an occurrence within
    /// the occurrence `within` (a path from the drawing's component) or
    /// that occurrence itself: what an occurrence's choice replaces.
    pub fn lies_within(&self, within: &[OccurrenceUid]) -> bool {
        !within.is_empty() && self.path().starts_with(within)
    }

    /// How closely it names a body placed at `path` (lower first), as a
    /// line style does ([`LineStyle::rank`]): 0 the body itself, then its
    /// occurrences from the deepest; None when it does not name the body.
    pub fn rank(&self, body: BodyUid, path: &[OccurrenceUid]) -> Option<usize> {
        match self.body {
            Some(own) => (own == body && self.path() == path).then_some(0),
            None => {
                let own = self.path();
                (!own.is_empty() && path.starts_with(own)).then(|| 1 + path.len() - own.len())
            }
        }
    }

    /// What it names in words, for agents: `the body F2.b0 in O1`, `the
    /// occurrence O1`.
    pub fn target_text(&self) -> String {
        let at = self
            .occurrence
            .as_ref()
            .filter(|p| !p.is_empty())
            .map_or(String::new(), |p| format!(" in {p}"));
        match &self.body {
            Some(body) => format!("the body {body}{at}"),
            None => match &self.occurrence {
                Some(p) => format!("the occurrence {p}"),
                None => "nothing".to_owned(),
            },
        }
    }

    /// What it names in plain words, for a person: `a body`, `an
    /// occurrence`.
    pub fn target_words(&self) -> &'static str {
        match (&self.body, &self.occurrence) {
            (Some(_), _) => "a body",
            (None, Some(_)) => "an occurrence",
            (None, None) => "nothing",
        }
    }

    /// Why it cannot be kept, if it cannot: it names nothing, or it
    /// chooses nothing.
    pub fn check(&self) -> Result<(), String> {
        if self.body.is_none() && self.path().is_empty() {
            return Err(
                "a choice of hidden and tangent edges names a body or an occurrence".to_owned(),
            );
        }
        if self.hidden.is_none() && self.tangent.is_none() {
            return Err(
                "a choice of hidden and tangent edges chooses hidden or tangent edges".to_owned(),
            );
        }
        Ok(())
    }
}

/// Whose coordinates a base view looks in (mitcad#3661, *Orient In*).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewFrame {
    /// The drawing's component's: the view follows how the occurrences it
    /// shows are placed in it.
    #[default]
    Assembly,
    /// The occurrence's own, which a view of one occurrence shows (a
    /// component or a subassembly): its origin and axes, its children where
    /// it places them, wherever the assembly puts it. A view of the Flat
    /// Pattern of a body an occurrence places (mitcad#7661) too: the body's
    /// own component's, so that the blank keeps its place on the sheet
    /// flipped or with the occurrence moved.
    Component,
}

impl ViewFrame {
    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Assembly => "assembly",
            Self::Component => "component",
        }
    }

    /// The frame a new view of `subject` takes when none is asked
    /// (mitcad#3661): a view of one occurrence, or of the Flat Pattern of a
    /// body an occurrence places (mitcad#7661), its own, any other the
    /// assembly's.
    pub fn default_for(subject: &Subject) -> Self {
        Self::Component.effective(subject)
    }

    /// What a view of `subject` kept in this frame looks in: the
    /// component's frame only for a view of what one occurrence places
    /// ([`Subject::oriented_in`]).
    pub fn effective(self, subject: &Subject) -> Self {
        match self {
            Self::Component if subject.oriented_in().is_some() => Self::Component,
            _ => Self::Assembly,
        }
    }
}

/// A width and a pattern chosen in a view (mitcad#1546) for the visible
/// lines of one model edge (`body` and its `edge`, by the edge's
/// topological name, so it follows the model), of one body (`body`), or of
/// every body an occurrence places (`occurrence` alone: a component and
/// its components). A body is where `occurrence` places it (a path from
/// the drawing's component; its own placement when left out), as a pick's
/// is. An edge's style wins over its body's, a body's over its
/// occurrence's, and a deeper occurrence's over the one it lies in. The
/// hidden lines keep the view's dashes and ink.
///
/// `shown` false (mitcad#5933, *Show line* cleared) leaves what it names
/// out of the view: its visible lines and its hidden ones too. `color`
/// (mitcad#5933) draws its visible lines in one of the annotations'
/// colors; None, the sheet's ink. `plain` (mitcad#6952): only whether the
/// lines are drawn is chosen (Hide Edge), no width, pattern or color; shown
/// again, each line is drawn as the view draws it, a tangent edge narrow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgeName>,
    pub width: PenWidth,
    pub pattern: PenPattern,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub shown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<AnnotationColor>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub plain: bool,
}

impl LineStyle {
    /// The occurrence path it names, empty for none.
    pub fn path(&self) -> &[OccurrenceUid] {
        self.occurrence.as_ref().map_or(&[], |p| p.0.as_slice())
    }

    /// Whether another names the same edge, body or occurrence.
    pub fn same_target(&self, other: &Self) -> bool {
        self.body == other.body && self.path() == other.path() && self.edge == other.edge
    }

    /// What it names in words: `the edge E… of F2.b0 in O1`, `the body
    /// F2.b0`, `the occurrence O1`.
    pub fn target_text(&self) -> String {
        let at = self
            .occurrence
            .as_ref()
            .filter(|p| !p.is_empty())
            .map_or(String::new(), |p| format!(" in {p}"));
        match (&self.body, &self.edge) {
            (Some(body), Some(edge)) => format!("the edge {edge} of {body}{at}"),
            (Some(body), None) => format!("the body {body}{at}"),
            (None, _) => match &self.occurrence {
                Some(p) => format!("the occurrence {p}"),
                None => "nothing".to_owned(),
            },
        }
    }

    /// What it names in plain words, for a person (mitcad#1612: no ids;
    /// [`Self::target_text`] is the agents'): `an edge of a body`, `a
    /// body`, `an occurrence`.
    pub fn target_words(&self) -> &'static str {
        match (&self.body, &self.edge) {
            (Some(_), Some(_)) => "an edge of a body",
            (Some(_), None) => "a body",
            (None, _) => match &self.occurrence {
                Some(_) => "an occurrence",
                None => "nothing",
            },
        }
    }

    /// How closely it names a body placed at `path` (lower first): 0 the
    /// body itself, then its occurrences from the deepest; None when it
    /// does not name the body. An edge's style is matched by its edge.
    pub fn rank(&self, body: BodyUid, path: &[OccurrenceUid]) -> Option<usize> {
        match self.body {
            Some(own) => (own == body && self.path() == path).then_some(0),
            None => {
                let own = self.path();
                (!own.is_empty() && path.starts_with(own)).then(|| 1 + path.len() - own.len())
            }
        }
    }

    /// Why it cannot be kept, if it cannot: it names nothing, or an edge
    /// without its body.
    pub fn check(&self) -> Result<(), String> {
        // An edge without its body says so first, whatever else it names.
        if self.edge.is_some() && self.body.is_none() {
            return Err("an edge's line style names its body".to_owned());
        }
        if self.body.is_none() && self.path().is_empty() {
            return Err("a line's style names a body, an edge of one, or an occurrence".to_owned());
        }
        Ok(())
    }
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn no_letter_offsets(offsets: &[P2; 2]) -> bool {
    *offsets == [[0.0; 2]; 2]
}

fn no_arrow_offsets(offsets: &[f64; 2]) -> bool {
    *offsets == [0.0; 2]
}

/// What a view is and where it looks from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ViewKind {
    Base {
        direction: ViewDirection,
    },
    Projected {
        parent: u32,
        /// Where it sits beside its parent.
        side: Side,
    },
    /// What lies on the normal side of the plane is taken away; the view
    /// looks at the cut along -normal.
    Section {
        /// The view the section line is drawn on; None for a section of a
        /// plane no view sees edge on (an export's).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<u32>,
        origin: Vec3,
        /// A unit vector.
        normal: Vec3,
        /// Where the section line runs on its parent: from and to along
        /// the line, in the parent's view millimetres from the origin's
        /// projection; across the parent when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<[f64; 2]>,
        letter: String,
        /// The cut faces hatched.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        hatch: bool,
        /// Limited to its line (mitcad#2479): only what lies on the
        /// normal side within `span` along the line goes, and only that
        /// stretch of the plane is cut and hatched; its mark on the parent
        /// runs along `span`. False (files from before it): the section of
        /// the whole plane, marked across the whole parent.
        #[serde(default, skip_serializing_if = "is_false")]
        bounded: bool,
        /// Its cutting line's legs when it has more than one (mitcad#3954:
        /// an offset or an angled section); `origin` is then its first
        /// corner, `normal` its first leg's and `span` its corners' run
        /// along the line. None: a straight line, as always.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<SectionPath>,
        /// A section view (what lies in the plane and behind it, as
        /// always) or a cross-section (what lies in the plane only,
        /// mitcad#3892). Left out: a section view, as files from before it.
        #[serde(default, skip_serializing_if = "SectionType::is_view")]
        section_type: SectionType,
        /// Where a cross-section is drawn (mitcad#3892): removed (a view
        /// of its own, as a section view is) or revolved onto its line on
        /// the parent. Left out: removed.
        #[serde(default, skip_serializing_if = "SectionPlacement::is_removed")]
        placement: SectionPlacement,
        /// Section Depth (mitcad#6983): how far behind the cut the view
        /// shows, model millimetres above 0 along the normal, behind each
        /// leg's own plane for a line of more than one leg. A
        /// cross-section keeps it unused: it shows nothing behind its
        /// plane. None, as files from before it: everything behind the
        /// cut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth: Option<f64>,
    },
    Detail {
        parent: u32,
        /// In the parent's view coordinates.
        center: P2,
        /// Model millimetres.
        radius: f64,
        letter: String,
    },
    /// An auxiliary view (mitcad#5184): its parent seen along a direction
    /// in the parent's plane square to a straight line on it (an edge
    /// picked there), so that a face the parent sees edge on along that
    /// line shows its true shape and size. It stands on the side of its
    /// parent it looks from (third angle) or on the other side (first
    /// angle), as a projected view does, and its parent carries a viewing
    /// arrow with its letter.
    Auxiliary {
        parent: u32,
        /// Where its viewing arrow points on its parent: the middle of the
        /// edge picked, in the model's coordinates.
        origin: Vec3,
        /// The direction to its eye, a unit vector square to its parent's
        /// (in the parent's plane), in the model's coordinates: so it
        /// follows the model and its parent's turns as a section's normal
        /// does.
        toward_eye: Vec3,
        letter: String,
    },
}

/// The axes of an auxiliary view (mitcad#5184) looking towards
/// `toward_eye` (square to the parent's eye) from a parent with these
/// axes: laid out on the sheet along its projection line, as a projected
/// view beside its parent is, so that what lies along the parent's line
/// square to the projection line keeps its place along it and the
/// parent's depth runs along the projection line, away from the parent.
/// A view to the parent's right (its eye the parent's x) gets a projected
/// view's axes. None when `toward_eye` is not square to the parent's eye.
pub fn auxiliary_axes(toward_eye: Vec3, parent: (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
    let (pe, px) = parent;
    if dot(toward_eye, pe).abs() > 1e-6 {
        return None;
    }
    let eye = unit(toward_eye)?;
    let py = cross(pe, px);
    let (e0, e1) = (dot(eye, px), dot(eye, py));
    // Along the parent's line square to the projection line.
    let along = cross(pe, eye);
    let x = std::array::from_fn(|i| -e0 * pe[i] - e1 * along[i]);
    Some((eye, unit(x)?))
}

/// The direction on the sheet from a parent with these axes towards the
/// side an auxiliary view looking towards `toward_eye` looks from
/// (mitcad#5184): its projection line, a unit vector; None when the
/// direction is not in the parent's plane.
pub fn auxiliary_sheet_direction(toward_eye: Vec3, parent: (Vec3, Vec3)) -> Option<P2> {
    let (pe, px) = parent;
    if dot(toward_eye, pe).abs() > 1e-6 {
        return None;
    }
    let py = cross(pe, px);
    let d = [dot(toward_eye, px), dot(toward_eye, py)];
    let length = d[0].hypot(d[1]);
    (length > 1e-9).then(|| [d[0] / length, d[1] / length])
}

/// Why a length is no Section Depth (mitcad#6983), if it is none.
pub fn check_section_depth(depth: f64) -> Result<(), String> {
    if depth.is_finite() && depth > 0.0 {
        Ok(())
    } else {
        Err("a section's depth is more than zero".to_owned())
    }
}

/// What a section shows (mitcad#3892, ISO 128-44).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionType {
    /// What lies in the cutting plane, hatched, and what is seen behind
    /// it.
    #[default]
    View,
    /// Only what lies in the cutting plane: the cut faces, hatched, and
    /// their outlines; nothing behind the plane.
    CrossSection,
}

impl SectionType {
    pub fn is_view(&self) -> bool {
        *self == Self::View
    }

    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::CrossSection => "cross_section",
        }
    }
}

/// Where a cross-section is drawn (mitcad#3892).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionPlacement {
    /// A view of its own on the sheet, beside the view its line is drawn
    /// on.
    #[default]
    Removed,
    /// Turned a quarter about an axis along its line onto the parent view
    /// and drawn there, at the parent's scale, over its line: the axis
    /// runs through the plane's `origin`, which the application puts in
    /// the middle of the cut faces' depth. It has no label and no section
    /// line of its own; a cross-section with a line on a parent only.
    Revolved,
}

impl SectionPlacement {
    pub fn is_removed(&self) -> bool {
        *self == Self::Removed
    }

    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Removed => "removed",
            Self::Revolved => "revolved",
        }
    }
}

/// The axes of a revolved cross-section (mitcad#3892) on a parent with
/// these axes: the plane (its normal at right angles to the parent's eye)
/// turned a quarter about the line's direction `normal x parent eye`, the
/// side it is seen from towards the parent's eye, so that its x and y fall
/// on the parent's. The eye is the plane's normal, as the kernel's section
/// asks. None when the parent does not see the plane edge on.
pub fn revolved_section_axes(normal: Vec3, parent: (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
    let (pe, px) = parent;
    if dot(normal, pe).abs() > 1e-6 {
        return None;
    }
    let u = unit(cross(normal, pe))?;
    // The turn back from the parent's plane: u stays, the parent's eye
    // goes to the normal and the normal to minus the parent's eye.
    let (a, b, c) = (dot(px, u), dot(px, normal), dot(px, pe));
    let x = std::array::from_fn(|i| a * u[i] - b * pe[i] + c * normal[i]);
    Some((normal, unit(x)?))
}

impl ViewKind {
    /// A cross-section revolved onto its parent (mitcad#3892).
    pub fn is_revolved(&self) -> bool {
        matches!(
            self,
            Self::Section {
                placement: SectionPlacement::Revolved,
                ..
            }
        )
    }

    pub fn parent(&self) -> Option<u32> {
        match self {
            Self::Base { .. } => None,
            Self::Projected { parent, .. }
            | Self::Detail { parent, .. }
            | Self::Auxiliary { parent, .. } => Some(*parent),
            Self::Section { parent, .. } => *parent,
        }
    }

    /// Its name in commands and files.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Base { .. } => "base",
            Self::Projected { .. } => "projected",
            Self::Section { .. } => "section",
            Self::Detail { .. } => "detail",
            Self::Auxiliary { .. } => "auxiliary",
        }
    }

    /// A section's, a detail's or an auxiliary view's letter: one sequence
    /// for the drawing (mitcad#5184).
    pub fn letter(&self) -> Option<&str> {
        match self {
            Self::Section { letter, .. }
            | Self::Detail { letter, .. }
            | Self::Auxiliary { letter, .. } => Some(letter),
            _ => None,
        }
    }

    /// Its letter to change, where it has one.
    pub fn letter_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Section { letter, .. }
            | Self::Detail { letter, .. }
            | Self::Auxiliary { letter, .. } => Some(letter),
            _ => None,
        }
    }
}

/// A base view's direction: a standard one (Z up: the front seen from -Y,
/// the top from +Z, the right from +X; the isometric ones from a corner
/// above or below), or a given one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewDirection {
    Named(StandardView),
    Given { toward_eye: Vec3, x_axis: Vec3 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandardView {
    Front,
    Back,
    Top,
    Bottom,
    Left,
    Right,
    /// From the front, right and above.
    Iso,
    IsoTopLeft,
    IsoBottomRight,
    IsoBottomLeft,
}

impl StandardView {
    pub const ALL: [Self; 10] = [
        Self::Front,
        Self::Back,
        Self::Top,
        Self::Bottom,
        Self::Left,
        Self::Right,
        Self::Iso,
        Self::IsoTopLeft,
        Self::IsoBottomRight,
        Self::IsoBottomLeft,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
            Self::Iso => "iso",
            Self::IsoTopLeft => "iso_top_left",
            Self::IsoBottomRight => "iso_bottom_right",
            Self::IsoBottomLeft => "iso_bottom_left",
        }
    }

    pub fn is_isometric(self) -> bool {
        matches!(
            self,
            Self::Iso | Self::IsoTopLeft | Self::IsoBottomRight | Self::IsoBottomLeft
        )
    }

    /// The direction to the eye and the view's x axis.
    pub fn axes(self) -> (Vec3, Vec3) {
        let corner = |x: f64, y: f64, z: f64| {
            let s = 1.0 / 3f64.sqrt();
            let eye = [x * s, y * s, z * s];
            let across = unit(cross([0.0, 0.0, 1.0], eye)).unwrap_or([1.0, 0.0, 0.0]);
            (eye, across)
        };
        match self {
            Self::Front => ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            Self::Back => ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
            Self::Top => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            Self::Bottom => ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
            Self::Left => ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            Self::Right => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            Self::Iso => {
                let (s3, s2) = (1.0 / 3f64.sqrt(), 1.0 / 2f64.sqrt());
                // As the export's isometric view (`ViewName::Iso`).
                ([s3, -s3, s3], [s2, s2, 0.0])
            }
            Self::IsoTopLeft => corner(-1.0, -1.0, 1.0),
            Self::IsoBottomRight => corner(1.0, -1.0, -1.0),
            Self::IsoBottomLeft => corner(-1.0, -1.0, -1.0),
        }
    }

    /// The standard view with these axes, if one has them.
    pub fn of_axes(toward_eye: Vec3, x_axis: Vec3) -> Option<Self> {
        let near = |a: Vec3, b: Vec3| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9);
        Self::ALL.into_iter().find(|v| {
            let (e, x) = v.axes();
            near(e, toward_eye) && near(x, x_axis)
        })
    }

    /// Whether a view looks along an isometric view's direction, however
    /// it is turned on the sheet (mitcad#729).
    pub fn isometric_eye(toward_eye: Vec3) -> bool {
        Self::ALL.into_iter().any(|v| {
            let (e, _) = v.axes();
            v.is_isometric() && (0..3).all(|i| (e[i] - toward_eye[i]).abs() < 1e-9)
        })
    }
}

/// A view's axes turned on the sheet by `degrees` counter-clockwise
/// (mitcad#729): what it shows turns that way, so its x axis turns the
/// other way about the direction to the eye.
pub fn rotated_axes(axes: (Vec3, Vec3), degrees: f64) -> (Vec3, Vec3) {
    if degrees == 0.0 {
        return axes;
    }
    let (e, x) = axes;
    let y = cross(e, x);
    let (s, c) = degrees.to_radians().sin_cos();
    (e, std::array::from_fn(|i| c * x[i] - s * y[i]))
}

impl ViewDirection {
    pub fn axes(&self) -> (Vec3, Vec3) {
        match self {
            Self::Named(view) => view.axes(),
            Self::Given { toward_eye, x_axis } => (*toward_eye, *x_axis),
        }
    }

    /// A direction from the eye's side and the view's up direction (the
    /// application's camera), made orthonormal.
    pub fn looking(toward_eye: Vec3, up: Vec3) -> Option<Self> {
        let eye = unit(toward_eye)?;
        let x_axis = unit(cross(up, eye))?;
        Some(Self::Given {
            toward_eye: eye,
            x_axis,
        })
    }

    fn check(&self) -> Result<(), String> {
        let (e, x) = self.axes();
        let length = |v: Vec3| dot(v, v).sqrt();
        if !(e.iter().chain(&x).all(|v| v.is_finite())
            && (length(e) - 1.0).abs() < 1e-6
            && (length(x) - 1.0).abs() < 1e-6
            && dot(e, x).abs() < 1e-6)
        {
            return Err(
                "a view's direction and x axis are unit vectors at right angles".to_owned(),
            );
        }
        Ok(())
    }
}

impl Serialize for ViewDirection {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Given {
            toward_eye: Vec3,
            x_axis: Vec3,
        }
        match self {
            Self::Named(view) => view.serialize(s),
            Self::Given { toward_eye, x_axis } => Given {
                toward_eye: *toward_eye,
                x_axis: *x_axis,
            }
            .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for ViewDirection {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Given {
            toward_eye: Vec3,
            x_axis: Vec3,
        }
        let value = serde_json::Value::deserialize(d)?;
        if value.is_string() {
            return serde_json::from_value::<StandardView>(value)
                .map(Self::Named)
                .map_err(serde::de::Error::custom);
        }
        let given: Given = serde_json::from_value(value).map_err(|e| {
            serde::de::Error::custom(format!(
                "a direction is a standard view's name or {{\"toward_eye\", \"x_axis\"}}: {e}"
            ))
        })?;
        Ok(Self::Given {
            toward_eye: given.toward_eye,
            x_axis: given.x_axis,
        })
    }
}

/// Where a projected view sits beside its parent on the sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Right,
    Left,
    Above,
    Below,
    AboveRight,
    AboveLeft,
    BelowRight,
    BelowLeft,
}

impl Side {
    pub const ALL: [Self; 8] = [
        Self::Right,
        Self::Left,
        Self::Above,
        Self::Below,
        Self::AboveRight,
        Self::AboveLeft,
        Self::BelowRight,
        Self::BelowLeft,
    ];

    /// The unit steps on the sheet: (right, up), each -1, 0 or 1.
    pub fn steps(self) -> (f64, f64) {
        match self {
            Self::Right => (1.0, 0.0),
            Self::Left => (-1.0, 0.0),
            Self::Above => (0.0, 1.0),
            Self::Below => (0.0, -1.0),
            Self::AboveRight => (1.0, 1.0),
            Self::AboveLeft => (-1.0, 1.0),
            Self::BelowRight => (1.0, -1.0),
            Self::BelowLeft => (-1.0, -1.0),
        }
    }

    /// The side a point lies on, seen from a view's centre: one of eight
    /// sectors of 45 degrees.
    pub fn towards(from: P2, to: P2) -> Self {
        let angle = (to[1] - from[1]).atan2(to[0] - from[0]).to_degrees();
        let sector = ((angle + 360.0 + 22.5) / 45.0).floor() as i64 % 8;
        match sector {
            0 => Self::Right,
            1 => Self::AboveRight,
            2 => Self::Above,
            3 => Self::AboveLeft,
            4 => Self::Left,
            5 => Self::BelowLeft,
            6 => Self::Below,
            _ => Self::BelowRight,
        }
    }

    pub fn is_corner(self) -> bool {
        let (x, y) = self.steps();
        x != 0.0 && y != 0.0
    }

    /// The axes of the view placed on this side of a parent with the given
    /// axes. Beside or above or below, an orthographic view seen from that
    /// side (third angle) or from the opposite one (first angle); at a
    /// corner, a view from that corner of the parent's (an isometric view
    /// of a standard one) whatever the projection method.
    pub fn axes(self, parent: (Vec3, Vec3), projection: Projection) -> (Vec3, Vec3) {
        let (e, x) = parent;
        let y = cross(e, x);
        let (sx, sy) = self.steps();
        let scale = |v: Vec3, k: f64| v.map(|c| c * k);
        let add = |a: Vec3, b: Vec3| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        if self.is_corner() {
            let eye = unit(add(e, add(scale(x, sx), scale(y, sy)))).unwrap_or(e);
            let across = unit(cross(y, eye)).unwrap_or(x);
            return (eye, across);
        }
        let sign = match projection {
            Projection::ThirdAngle => 1.0,
            Projection::FirstAngle => -1.0,
        };
        if sx != 0.0 {
            let eye = scale(x, sx * sign);
            (eye, cross(y, eye))
        } else {
            (scale(y, sy * sign), x)
        }
    }

    /// Where this side's view is kept in line with its parent: the sheet
    /// axis both share (0: the same x, 1: the same y), none at a corner.
    pub fn aligned_axis(self) -> Option<usize> {
        match self {
            Self::Right | Self::Left => Some(1),
            Self::Above | Self::Below => Some(0),
            _ => None,
        }
    }
}

/// How a view is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewStyle {
    /// Hidden edges, dashed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden_lines: bool,
    /// Edges between faces that meet tangentially, thin.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tangent_edges: bool,
    /// The faces shaded under the lines.
    #[serde(default, skip_serializing_if = "is_false")]
    pub shaded: bool,
    /// Projected from a triangulation (quicker on large bodies) instead of
    /// the exact edges.
    #[serde(default, skip_serializing_if = "is_false")]
    pub polygonal: bool,
    /// Its projected model strokes drawn over the shading (mitcad#4621,
    /// Edges): on unless turned off, and turned off only where the view is
    /// shaded. Off, the sheet, the PDF, the SVG and the print show the
    /// faces alone (no outlines, hole rims, hidden or tangent edges); the
    /// projection stays for the view's box and its annotations' references,
    /// and the DXF and the DWG, which draw no shading, keep the lines.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub edges: bool,
}

impl Default for ViewStyle {
    fn default() -> Self {
        Self {
            hidden_lines: false,
            tangent_edges: false,
            shaded: false,
            polygonal: false,
            edges: true,
        }
    }
}

impl ViewStyle {
    /// Whether its projected model strokes are drawn on the sheet
    /// (mitcad#4621): always but where it is shaded with Edges off.
    pub fn draws_edges(&self) -> bool {
        self.edges || !self.shaded
    }
}

/// What a base view shows, in the drawing's component. Visibility in the
/// 3D view decides nothing a view keeps (mitcad#1293): a view placed with
/// the whole component records the bodies shown then as its `Bodies`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Subject {
    /// Every body of the component and its occurrences shown in the 3D
    /// view: what a command's `design` asks for, recorded as `Bodies` when
    /// a view takes it; a view of a design file written before mitcad#1293
    /// is pinned to it when the design is opened
    /// ([`DrawingView::has_unrecorded_subject`]).
    #[default]
    Design,
    /// Every body of one occurrence (a path from the drawing's component)
    /// and its occurrences, shown in the 3D view or not.
    Occurrence { occurrence: OccurrencePath },
    /// Chosen bodies, each where an occurrence places it (a path from the
    /// drawing's component) or, when left out, wherever the design places
    /// it; one that is gone is left out with a warning.
    Bodies { bodies: Vec<SubjectBody> },
    /// A sheet-metal body's Flat Pattern (mitcad#2280): its developed
    /// blank with the body's own Flat Pattern settings, where an occurrence
    /// places the body (as a chosen body's), seen square on along the
    /// pattern's frame so that it is the cut sheet's and the DXF's picture;
    /// with its bend lines, each with its note (`bend_notes`, on unless
    /// turned off). A base view of it keeps that direction whatever it is
    /// given; it has no projected, auxiliary or section views. A body
    /// whose pattern cannot be made keeps the view, not drawn, with the
    /// reason.
    /// `flipped` (mitcad#4696, Flip, off unless set) shows the blank seen
    /// from the other side of the body's Seen From: its frame, outline and
    /// bend directions as the Flat Pattern of that side has them, the
    /// body's settings unchanged. A view written before it follows the
    /// body's Seen From.
    FlatPattern {
        body: BodyUid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        occurrence: Option<OccurrencePath>,
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        bend_notes: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        flipped: bool,
    },
    /// A model space viewport (mitcad#4734): a window of the drawing's
    /// model space (model millimetres) drawn at `scale`, without the
    /// layers frozen in it (by their handles) as well as those frozen or
    /// off in the drawing. Its curves come straight from the model space,
    /// cut to the window ([`super::drafting_def::viewport_projection`]);
    /// the window's middle is the view's origin, at its place on the
    /// sheet. Only a base view shows one; of it only detail views are made
    /// (mitcad#6960, [`super::model_space_detail`]). Its scale is its own:
    /// the view's `scale` is left out.
    /// `hide_frame` (mitcad#5813, Show Frame off; shown unless set): its
    /// frame, the paper space `VIEWPORT`, is not drawn on the sheet nor
    /// plotted, and a DXF or DWG file has it on the `Defpoints` layer.
    ModelSpace {
        window: Rect,
        scale: f64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        frozen_layers: Vec<Handle>,
        #[serde(default, skip_serializing_if = "is_false")]
        hide_frame: bool,
    },
    /// The bodies a Display State of the design shows (mitcad#5538, by
    /// name: `document/display_states.rs`), in the drawing's component,
    /// worked out whenever the view is drawn without applying the state:
    /// its kinds, folder eyes, isolation and light bulbs. Renaming the
    /// state renames it here; a state that is gone leaves the view drawing
    /// what the 3D view shows (as `Design`) with a warning.
    DisplayState { name: String },
}

impl Subject {
    /// A model space viewport's window, scale and frozen layers
    /// (mitcad#4734), if it is one.
    pub fn model_space(&self) -> Option<(&Rect, f64, &[Handle])> {
        match self {
            Self::ModelSpace {
                window,
                scale,
                frozen_layers,
                ..
            } => Some((window, *scale, frozen_layers)),
            _ => None,
        }
    }

    /// Whether it is a model space viewport whose frame is hidden
    /// (mitcad#5813, Show Frame off).
    pub fn frame_hidden(&self) -> bool {
        matches!(
            self,
            Self::ModelSpace {
                hide_frame: true,
                ..
            }
        )
    }

    /// The occurrence whose own coordinates a view of it can look in
    /// ([`ViewFrame::Component`]): the one it shows, or the one that places
    /// the body whose Flat Pattern it shows (mitcad#7661).
    pub fn oriented_in(&self) -> Option<&OccurrencePath> {
        match self {
            Self::Occurrence { occurrence } => Some(occurrence),
            Self::FlatPattern {
                occurrence: Some(occurrence),
                ..
            } if !occurrence.is_empty() => Some(occurrence),
            _ => None,
        }
    }

    /// A Flat Pattern's body and its occurrence (mitcad#2280), if it is
    /// one.
    pub fn flat_pattern(&self) -> Option<(BodyUid, Option<&OccurrencePath>)> {
        match self {
            Self::FlatPattern {
                body, occurrence, ..
            } => Some((*body, occurrence.as_ref())),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubjectBody {
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
}

/// A band of a view taken out: from `from` to `to` (view millimetres)
/// across `direction`, the two sides moved together to `gap` millimetres
/// of paper apart.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewBreak {
    pub direction: BreakDirection,
    pub from: f64,
    pub to: f64,
    #[serde(default = "default_gap")]
    pub gap: f64,
}

/// A local section of a view (mitcad#3519): what lies inside `boundary`
/// (a closed polygon in the view's coordinates, view millimetres, the last
/// corner not repeated) and less than `depth` (model millimetres) behind
/// the front of what the view shows goes, and the faces cut on the plane
/// at that depth within the boundary are hatched. The rest of the view
/// stays as it is.
///
/// How the boundary runs between its corners (mitcad#3589): straight,
/// a thin freehand line or a spline through them (`shape`); a boundary of
/// lines and arcs drawn in the view keeps them as its own `sides` (its
/// corners then none). Old files, without `shape`, are straight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalSection {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundary: Vec<P2>,
    pub depth: f64,
    #[serde(default, skip_serializing_if = "BoundaryShape::is_straight")]
    pub shape: BoundaryShape,
    /// A sketched boundary's lines and arcs in the view's coordinates,
    /// joined end to end (mitcad#3589); empty for the other shapes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<BoundarySide>,
    /// The ids of the lines and arcs drawn in the view that a sketched
    /// boundary runs along, in its order (mitcad#3614): `sides` follow them
    /// when they are edited ([`Drawing::relink_local_sections`]). Empty for
    /// the other shapes and for a sketched boundary of a file saved before
    /// (its `sides` a copy).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketch: Vec<u32>,
    /// What its depth is measured to, when the model sets it (mitcad#3854):
    /// an edge, an axis or a hole's centre picked on another view. Its
    /// plane then lies through that, square to the view, and follows the
    /// model; `depth` is kept for when the reference is given up, and cuts
    /// while the reference is lost. None: `depth` from the front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_from: Option<LocalDepthRef>,
}

/// What a local section's depth is measured to (mitcad#3854): model
/// topology (`pick`: an edge whose points all lie at one depth in the
/// local section's view, a circle's or an arc's centre, a point of an
/// edge, or a round face's axis lying across the view) picked on the view
/// `view` of the same sheet. That view shows what the local section's view
/// shows (both come from the same base view) and looks across its
/// direction, so the depth is seen there; the reference is kept by its
/// topological names, so it follows the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalDepthRef {
    pub view: u32,
    pub pick: ViewPick,
}

/// The fewest corners of a local section's boundary.
pub const LOCAL_SECTION_CORNERS: usize = 3;

impl LocalSection {
    /// The boundary closed: at least three corners, points (or a sketched
    /// boundary's sides joined end to end, each of a size), its sides not
    /// crossing, enclosing an area; and a depth more than zero.
    pub fn check(&self) -> Result<(), String> {
        if self.shape == BoundaryShape::Sketched {
            if self.sides.is_empty() {
                return Err("a sketched boundary needs the lines and arcs it runs along".to_owned());
            }
            if !self.sides.iter().all(BoundarySide::is_valid) {
                return Err("a local section's sides are lines and arcs of a size".to_owned());
            }
            let n = self.sides.len();
            let joined = (0..n).all(|i| {
                let (end, next) = (self.sides[i].end(), self.sides[(i + 1) % n].start());
                (end[0] - next[0]).hypot(end[1] - next[1]) <= BOUNDARY_JOIN
            });
            if !joined {
                return Err("the lines and arcs drawn there do not close a boundary".to_owned());
            }
        } else {
            if self.boundary.len() < LOCAL_SECTION_CORNERS {
                return Err("a local section's boundary needs at least three corners".to_owned());
            }
            if !self.boundary.iter().flatten().all(|v| v.is_finite()) {
                return Err("a local section's corners are points".to_owned());
            }
            if !self.sides.is_empty() {
                return Err("only a sketched boundary has sides of its own".to_owned());
            }
            if !self.sketch.is_empty() {
                return Err(
                    "only a sketched boundary runs along lines drawn in the view".to_owned(),
                );
            }
        }
        if !(self.depth.is_finite() && self.depth > 0.0) {
            return Err("a local section's depth is more than zero".to_owned());
        }
        let outline = self.outline();
        let n = outline.len();
        let side = |i: usize| (outline[i], outline[(i + 1) % n]);
        for i in 0..n {
            for j in i + 1..n {
                // Neighbouring sides share a corner.
                if j == i + 1 || (i == 0 && j == n - 1) {
                    continue;
                }
                let (a, b) = side(i);
                let (c, d) = side(j);
                if segments_cross(a, b, c, d) {
                    return Err("a local section's boundary crosses itself".to_owned());
                }
            }
        }
        if polygon_area(&outline).abs() < 1e-9 {
            return Err("a local section's boundary encloses no area".to_owned());
        }
        Ok(())
    }

    /// A linked sketched boundary's sides made again of the view's drawn
    /// lines and arcs (`items`) it runs along (mitcad#3614), their ends
    /// joining within `join` view mm. While they do not close it (all of
    /// them, one loop: a corner is moved by editing one line after the
    /// other) it keeps the sides it had; refused in words when one of them
    /// is gone. Nothing for the other boundaries.
    pub fn relink(&mut self, items: &[SketchItem], join: f64) -> Result<(), String> {
        if self.shape != BoundaryShape::Sketched || self.sketch.is_empty() {
            return Ok(());
        }
        match local_boundary::linked_loop(items, &self.sketch, join) {
            Ok(found) if found.items.len() == self.sketch.len() => {
                self.sides = found.sides;
                self.sketch = found.items;
                Ok(())
            }
            Err(local_boundary::LoopFault::Gone) => {
                Err(local_boundary::LINKED_LINE_GONE.to_owned())
            }
            // Open, branching or closed before the last: as it was.
            _ => Ok(()),
        }
    }

    /// Its boundary's sides as the kernel cuts along them (mitcad#3589).
    pub fn boundary_sides(&self) -> Vec<BoundarySide> {
        match self.shape {
            BoundaryShape::Straight => local_boundary::straight_sides(&self.boundary),
            BoundaryShape::Freehand => local_boundary::freehand_sides(&self.boundary),
            BoundaryShape::Spline => local_boundary::spline_sides(&self.boundary),
            BoundaryShape::Sketched => self.sides.clone(),
        }
    }

    /// Its boundary as a closed polygon: a straight one's corners, else
    /// the points along its sides.
    pub fn outline(&self) -> Vec<P2> {
        match self.shape {
            BoundaryShape::Straight => self.boundary.clone(),
            _ => boundary_outline(&self.boundary_sides()),
        }
    }

    /// Whether its boundary and another's overlap: a side of one crosses
    /// a side of the other, or one lies inside the other.
    pub fn overlaps(&self, other: &Self) -> bool {
        let sides = |p: &[P2]| -> Vec<(P2, P2)> {
            (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect()
        };
        let (mine, theirs) = (self.outline(), other.outline());
        let (Some(&my_first), Some(&their_first)) = (mine.first(), theirs.first()) else {
            return false;
        };
        let their_sides = sides(&theirs);
        sides(&mine).iter().any(|(a, b)| {
            their_sides
                .iter()
                .any(|(c, d)| segments_cross(*a, *b, *c, *d))
        }) || polygon_contains(&mine, their_first)
            || polygon_contains(&theirs, my_first)
    }

    /// Carried with its view (mitcad#3589): its corners and sides by `f`
    /// (a turn by `turn` radians and a move).
    pub fn carried(&mut self, f: &dyn Fn(P2) -> P2, turn: f64) {
        for p in &mut self.boundary {
            *p = f(*p);
        }
        for side in &mut self.sides {
            side.carried(f, turn);
        }
    }

    /// Mirrored with its view (mitcad#4827: a Flat Pattern view seen from
    /// the other side): its corners and sides by `mirror` (a reflection
    /// about the origin of the view's coordinates), each side still running
    /// from where the one before it ends. Its depth stays: it cuts as deep
    /// from the side the view now looks from.
    pub fn mirrored(&mut self, mirror: [[f64; 2]; 2]) {
        for p in &mut self.boundary {
            *p = super::mirrored_point(mirror, *p);
        }
        for side in &mut self.sides {
            side.mirrored(mirror);
        }
    }

    /// As the kernel takes it: a straight boundary by its corners, the
    /// others by their sides and the points along them.
    pub fn cut(&self) -> LocalCut {
        let sides = match self.shape {
            BoundaryShape::Straight => Vec::new(),
            _ => self.boundary_sides(),
        };
        // A reference's level is worked out where the model is known
        // (mitcad#3854, the API's evaluation of the views).
        LocalCut {
            boundary: self.outline(),
            depth: self.depth,
            sides,
            level: None,
        }
    }
}

/// A closed polygon's signed area (counter-clockwise positive).
fn polygon_area(p: &[P2]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// Whether the segments `a`-`b` and `c`-`d` meet (touching included).
fn segments_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    const EPS: f64 = 1e-12;
    let orient =
        |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let on = |p: P2, q: P2, r: P2| {
        r[0] >= p[0].min(q[0]) - EPS
            && r[0] <= p[0].max(q[0]) + EPS
            && r[1] >= p[1].min(q[1]) - EPS
            && r[1] <= p[1].max(q[1]) + EPS
    };
    let (o1, o2, o3, o4) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    if ((o1 > EPS && o2 < -EPS) || (o1 < -EPS && o2 > EPS))
        && ((o3 > EPS && o4 < -EPS) || (o3 < -EPS && o4 > EPS))
    {
        return true;
    }
    (o1.abs() <= EPS && on(a, b, c))
        || (o2.abs() <= EPS && on(a, b, d))
        || (o3.abs() <= EPS && on(c, d, a))
        || (o4.abs() <= EPS && on(c, d, b))
}

/// The paper left between the two sides of a break, mm.
pub const BREAK_GAP: f64 = 6.0;

fn default_gap() -> f64 {
    BREAK_GAP
}

/// The view axis a break shortens: horizontal (its x, the break lines
/// upright) or vertical (its y).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakDirection {
    Horizontal,
    Vertical,
}

impl BreakDirection {
    pub fn axis(self) -> usize {
        match self {
            Self::Horizontal => 0,
            Self::Vertical => 1,
        }
    }
}

/// Why a projected, auxiliary or section view is not made from a view of
/// the drawing's 2D model space, or from a detail of one (mitcad#6960).
pub const NO_VIEW_OF_DRAFTING: &str = "A view of the drafting cannot be the parent of this \
                                       view: use Plot to Sheet for another area or scale.";

/// The letters of sections and details, in turn (I, O and Q left out,
/// as they read as digits).
pub const LETTERS: &str = "ABCDEFGHJKLMNPRSTUVWXYZ";

impl DrawingView {
    /// Whether its subject is the whole component, worked out from what
    /// the 3D view shows (mitcad#1293): a base view, or a laid out section
    /// without a parent, of a design file written before views recorded
    /// their bodies.
    pub fn has_unrecorded_subject(&self) -> bool {
        matches!(
            self.kind,
            ViewKind::Base { .. } | ViewKind::Section { parent: None, .. }
        ) && matches!(self.subject, None | Some(Subject::Design))
    }
}

impl Drawing {
    /// Whether a view of it has its subject unrecorded
    /// ([`DrawingView::has_unrecorded_subject`]); a cut sheet's parts are
    /// its own.
    pub fn has_unrecorded_subject(&self) -> bool {
        self.cut_sheet.is_none()
            && self
                .sheets
                .iter()
                .flat_map(|s| &s.views)
                .any(DrawingView::has_unrecorded_subject)
    }

    /// The view of this id and its sheet.
    pub fn find_view(&self, id: u32) -> Option<(usize, &DrawingView)> {
        self.sheets
            .iter()
            .enumerate()
            .find_map(|(i, s)| s.view(id).map(|v| (i, v)))
    }

    /// The linked drawing view of this id and its sheet (mitcad#3661).
    pub fn find_linked(&self, id: u32) -> Option<(usize, &LinkedView)> {
        self.sheets
            .iter()
            .enumerate()
            .find_map(|(i, s)| s.linked_view(id).map(|l| (i, l)))
    }

    /// The next free view id.
    pub fn next_view_id(&self) -> u32 {
        self.sheets
            .iter()
            .flat_map(|s| {
                s.views
                    .iter()
                    .map(|v| v.id)
                    .chain(s.linked.iter().map(|l| l.id))
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    /// The first letter no section or detail of the drawing has.
    pub fn next_letter(&self) -> String {
        let used: Vec<&str> = self
            .sheets
            .iter()
            .flat_map(|s| &s.views)
            .filter_map(|v| v.kind.letter())
            .collect();
        for round in 1.. {
            for c in LETTERS.chars() {
                let letter = c.to_string().repeat(round);
                if !used.contains(&letter.as_str()) {
                    return letter;
                }
            }
        }
        unreachable!("the rounds go on")
    }

    /// The ids of its annotations, text notes and what is drawn outside
    /// the model in its views (mitcad#729), sheet by sheet; and of the
    /// sheets' items of a file written before mitcad#4734 not yet moved
    /// into their paper spaces. Not the paper spaces' items: their numbers
    /// are their handles, past the others ([`Drawing::next_annotation_id`]).
    pub(crate) fn annotation_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.sheets.iter().flat_map(|s| {
            s.views
                .iter()
                .flat_map(|v| {
                    v.annotations
                        .iter()
                        .map(|a| a.id)
                        .chain(v.sketch.iter().map(SketchItem::id))
                })
                .chain(s.notes.iter().map(|n| n.id))
                .chain(s.legacy_sketch.iter().map(SketchItem::id))
                .chain(s.drawn_annotations.iter().map(|a| a.id()))
                .chain(s.inspection.ids())
                .chain(s.parameter_tables.iter().map(|t| t.id))
        })
    }

    /// The sheet of the annotation of what is drawn on a sheet
    /// (mitcad#5553) of this id.
    pub fn find_drawn_annotation(&self, id: u32) -> Option<usize> {
        self.sheets
            .iter()
            .position(|s| s.drawn_annotations.iter().any(|a| a.id() == id))
    }

    /// Where a line, an arc or a text drawn outside the model is: its
    /// sheet, and the view it is drawn in (None: on the sheet, in its paper
    /// space, mitcad#4734).
    pub fn find_sketch(&self, id: u32) -> Option<(usize, Option<u32>)> {
        self.sheets.iter().enumerate().find_map(|(i, s)| {
            s.views
                .iter()
                .find(|v| v.sketch.iter().any(|k| k.id() == id))
                .map(|v| (i, Some(v.id)))
                .or_else(|| {
                    (s.legacy_sketch.iter().any(|k| k.id() == id)
                        || self.sheet_sketch_item(i, id).is_some())
                    .then_some((i, None))
                })
        })
    }

    /// The next free annotation id: past every id and every handle its
    /// drafting gave out (mitcad#4734), so that a sheet's item drawn next
    /// can keep it as its handle.
    pub fn next_annotation_id(&self) -> u32 {
        (self.annotation_ids().max().unwrap_or(0) + 1).max(self.next_handle_value())
    }

    /// Where an annotation or a text note is: its sheet, and the view it
    /// is on (None for a text note); a line, an arc or a text drawn
    /// outside the model too ([`Drawing::find_sketch`]).
    pub fn find_annotation(&self, id: u32) -> Option<(usize, Option<u32>)> {
        self.sheets
            .iter()
            .enumerate()
            .find_map(|(i, s)| {
                s.views
                    .iter()
                    .find(|v| v.annotations.iter().any(|a| a.id == id))
                    .map(|v| (i, Some(v.id)))
                    .or_else(|| s.notes.iter().any(|n| n.id == id).then_some((i, None)))
            })
            .or_else(|| self.find_sketch(id))
            // An annotation of what is drawn on the sheet (mitcad#5553).
            .or_else(|| self.find_drawn_annotation(id).map(|i| (i, None)))
            // An inspection balloon, a fiducial or an inspection table
            // (mitcad#6963).
            .or_else(|| self.find_inspection(id).map(|(i, _)| (i, None)))
            // A table of the design's parameters (mitcad#8220).
            .or_else(|| self.find_parameter_table(id).map(|i| (i, None)))
    }

    /// The datum letters of its datum labels.
    pub fn datum_letters(&self) -> Vec<String> {
        self.sheets
            .iter()
            .flat_map(|s| &s.views)
            .flat_map(|v| &v.annotations)
            .filter_map(|a| a.letter.clone())
            .collect()
    }

    /// The datum letters its feature control frames refer to.
    pub fn frame_datums(&self) -> Vec<String> {
        self.sheets
            .iter()
            .flat_map(|s| &s.views)
            .flat_map(|v| &v.annotations)
            .filter_map(|a| a.frame.as_ref())
            .flat_map(|f| f.datums.iter().cloned())
            .collect()
    }

    /// Changes its sheets one by one with `edit`, which says whether it
    /// changed the sheet (mitcad#4828): a sheet it leaves alone stays the
    /// pointer it was, shared with the states that hold it
    /// ([`Shared::change`]). Whether any sheet changed.
    pub fn change_sheets(&mut self, mut edit: impl FnMut(&mut DrawingSheet) -> bool) -> bool {
        let mut changed = false;
        for sheet in &mut self.sheets {
            changed |= Shared::change(sheet, &mut edit);
        }
        changed
    }
}

impl Drawing {
    /// Turns the datums its frames refer to, and with `labels` its datum
    /// labels' letters, after `renamed` (old letter to new); whether
    /// anything changed.
    pub(crate) fn reletter(
        &mut self,
        renamed: &std::collections::BTreeMap<String, String>,
        labels: bool,
    ) -> bool {
        // Sheet by sheet: one without such a letter stays shared
        // (mitcad#4828).
        self.change_sheets(|sheet| {
            let mut changed = false;
            let annotations = sheet
                .views
                .iter_mut()
                .flat_map(|v| v.annotations.iter_mut());
            for annotation in annotations {
                if labels
                    && let Some(letter) = &mut annotation.letter
                    && let Some(new) = renamed.get(letter.as_str())
                {
                    letter.clone_from(new);
                    changed = true;
                }
                if let Some(frame) = &mut annotation.frame {
                    for datum in &mut frame.datums {
                        if let Some(new) = renamed.get(datum.as_str()) {
                            datum.clone_from(new);
                            changed = true;
                        }
                    }
                }
            }
            changed
        })
    }

    /// Its linked sketched local sections made again of the lines and
    /// arcs drawn in their views (mitcad#3614), where one of those lines
    /// and arcs differs from `old`'s (the drawing before the change; all of
    /// them without one): so that an edit of the drawn lines moves the
    /// local section, while a change of anything else (a view's scale,
    /// whose paper tolerance of the drawn ends would differ) leaves it as
    /// it is ([`LocalSection::relink`]: while they do not close it, it
    /// stays as it was). Refused in words when a line or arc it runs along
    /// is gone.
    pub fn relink_local_sections(&mut self, old: Option<&Drawing>) -> Result<(), String> {
        let old_items = |view: u32, ids: &[u32]| -> Option<Vec<SketchItem>> {
            let found = old?
                .sheets
                .iter()
                .flat_map(|s| &s.views)
                .find(|v| v.id == view)?;
            Some(
                found
                    .sketch
                    .iter()
                    .filter(|k| ids.contains(&k.id()))
                    .cloned()
                    .collect(),
            )
        };
        for (i, sheet) in self.sheets.iter_mut().enumerate() {
            // A sheet held as it was (the same pointer as the old
            // drawing's at its place) has its drawn lines as they were: it
            // is neither read nor copied (mitcad#4828).
            if old
                .and_then(|old| old.sheets.get(i))
                .is_some_and(|before| Shared::ptr_eq(before, sheet))
            {
                continue;
            }
            // Nothing to relink: the sheet is left as it is, not copied.
            if sheet
                .views
                .iter()
                .all(|v| v.local_sections.iter().all(|l| l.sketch.is_empty()))
            {
                continue;
            }
            let sheet = Shared::make_mut(sheet);
            let scales: Vec<f64> = sheet.views.iter().map(|v| sheet.scale(v.id)).collect();
            for (view, scale) in sheet.views.iter_mut().zip(scales) {
                let join = local_boundary::SKETCH_JOIN / scale.max(1e-9);
                for local in &mut view.local_sections {
                    if local.sketch.is_empty() {
                        continue;
                    }
                    let now: Vec<SketchItem> = view
                        .sketch
                        .iter()
                        .filter(|k| local.sketch.contains(&k.id()))
                        .cloned()
                        .collect();
                    if old_items(view.id, &local.sketch).is_some_and(|before| before == now)
                        && now.len() == local.sketch.len()
                    {
                        continue;
                    }
                    local.relink(&view.sketch, join)?;
                }
            }
        }
        Ok(())
    }

    /// Why the drawing cannot be kept, if it cannot (not its geometry).
    pub fn check(&self) -> Result<(), String> {
        self.check_parts(None)
    }

    /// What of the drawing differs from `old` (mitcad#4731), part by part:
    /// each sheet at its place, and the rest (its name, defaults, cut
    /// sheet, revisions, number of sheets) as one; none when nothing does.
    /// A sheet that is the same pointer as the old one at its place is
    /// unchanged without being read (mitcad#4828: a command copies only the
    /// sheet it changes); another's comparison stops at its first
    /// difference.
    pub fn changes_from(&self, old: &Drawing) -> Option<DrawingChanges> {
        let rest = self.uid != old.uid
            || self.name != old.name
            || self.component != old.component
            || self.exported != old.exported
            || self.defaults != old.defaults
            || self.sheets.len() != old.sheets.len()
            || self.cut_sheet != old.cut_sheet
            || self.instructions != old.instructions
            || self.revisions != old.revisions
            // Its spaces by pointer, then by their chunks' tokens.
            || self.drafting != old.drafting;
        let sheets: Vec<bool> = self
            .sheets
            .iter()
            .enumerate()
            .map(|(i, sheet)| old.sheets.get(i) != Some(sheet))
            .collect();
        (rest || sheets.contains(&true)).then_some(DrawingChanges { rest, sheets })
    }

    /// Why the drawing, changed from one that could be kept, cannot be kept
    /// (mitcad#4731): [`Drawing::check`] of what `changes` says changed (its
    /// sheets that changed, its defaults, cut sheet and revisions when the
    /// rest did), with the rules over the whole drawing (each view id,
    /// annotation id and datum letter once) as before.
    pub fn check_changes(&self, changes: &DrawingChanges) -> Result<(), String> {
        self.check_parts(Some(changes))
    }

    /// [`Drawing::check`] of every part (`changes` none), or of the parts
    /// `changes` names.
    fn check_parts(&self, changes: Option<&DrawingChanges>) -> Result<(), String> {
        let rest = changes.is_none_or(|c| c.rest);
        let sheet_changed =
            |i: usize| changes.is_none_or(|c| c.sheets.get(i).copied().unwrap_or(true));
        if self.name.trim().is_empty() {
            return Err("a drawing needs a name".to_owned());
        }
        if self.sheets.is_empty() {
            return Err(format!("{}: a drawing needs a sheet", self.name));
        }
        if rest {
            self.defaults
                .check()
                .map_err(|e| format!("{}: {e}", self.name))?;
            // Assembly instructions (mitcad#7285).
            if let Some(instructions) = &self.instructions {
                instructions
                    .check()
                    .map_err(|e| format!("{}: {e}", self.name))?;
            }
        }
        // A cut sheet (mitcad#853) is its material and its parts: one
        // sheet, nothing drawn on it of its own.
        if let Some(cut) = &self.cut_sheet {
            if rest {
                cut.check().map_err(|e| format!("{}: {e}", self.name))?;
            }
            let plain = self.sheets.iter().all(|s| {
                s.views.is_empty()
                    && s.linked.is_empty()
                    && s.notes.is_empty()
                    && s.legacy_sketch.is_empty()
                    && s.drawn_annotations.is_empty()
                    && s.links.is_empty()
                    && s.inspection.is_empty()
                    && s.parameter_tables.is_empty()
                    && s.template.is_none()
            }) && self
                .drafting
                .get()
                .is_none_or(|d| d.papers.values().all(|p| p.is_empty()));
            if self.sheets.len() != 1 || !plain || !self.revisions.is_empty() {
                return Err(format!(
                    "{} is a cut sheet: it holds parts only, on one sheet (add_cut_sheet_parts)",
                    self.name
                ));
            }
        }
        // Each id and letter once over the whole drawing, whatever changed;
        // kept in sets, so that a large drawing is checked in one pass.
        let mut ids = std::collections::HashSet::new();
        for (i, sheet) in self.sheets.iter().enumerate() {
            if sheet_changed(i) {
                sheet
                    .check()
                    .map_err(|e| format!("{} sheet {}: {e}", self.name, i + 1))?;
            }
            let linked = sheet.linked.iter().map(|l| l.id);
            for id in sheet.views.iter().map(|v| v.id).chain(linked) {
                if !ids.insert(id) {
                    return Err(format!("{}: view {id} is listed more than once", self.name));
                }
            }
        }
        // Each paper space for one sheet (mitcad#4734).
        let mut papers = std::collections::HashSet::new();
        for key in self.sheets.iter().filter_map(|s| s.paper.as_ref()) {
            if !papers.insert(key) {
                return Err(format!(
                    "{}: paper space {key} is given to two sheets",
                    self.name
                ));
            }
        }
        let mut annotations = std::collections::HashSet::new();
        for id in self.annotation_ids() {
            if id == 0 {
                return Err(format!("{}: annotation ids start from 1", self.name));
            }
            if !annotations.insert(id) {
                return Err(format!(
                    "{}: annotation {id} is listed more than once",
                    self.name
                ));
            }
        }
        // Each inspection item's number once (mitcad#6963).
        self.check_inspection()
            .map_err(|e| format!("{}: {e}", self.name))?;
        // Each leader's and offset's id once (mitcad#5816).
        let mut links = std::collections::HashSet::new();
        for id in self
            .sheets
            .iter()
            .flat_map(|s| s.links.iter().map(|l| l.id))
        {
            if !links.insert(id) {
                return Err(format!("{}: link {id} is listed more than once", self.name));
            }
        }
        let mut letters = std::collections::HashSet::new();
        for letter in self.datum_letters() {
            if letters.contains(&letter) {
                return Err(format!("{}: datum {letter} is there twice", self.name));
            }
            letters.insert(letter);
        }
        if !rest {
            return Ok(());
        }
        for (i, revision) in self.revisions.iter().enumerate() {
            revision
                .check()
                .map_err(|e| format!("{}: {e}", self.name))?;
            if self.revisions[..i]
                .iter()
                .any(|r| r.letter == revision.letter)
            {
                return Err(format!(
                    "{}: revision {} is there twice",
                    self.name, revision.letter
                ));
            }
        }
        Ok(())
    }
}

impl DrawingSheet {
    /// An empty sheet.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            size: SheetSize::default(),
            orientation: Orientation::default(),
            projection: Projection::default(),
            title_block: TitleBlock::default(),
            template: None,
            units: None,
            chosen_scale: None,
            annotations: Annotations::default(),
            views: Vec::new(),
            notes: Vec::new(),
            legacy_sketch: Vec::new(),
            paper: None,
            hatches: Vec::new(),
            linked: Vec::new(),
            drawn_annotations: Vec::new(),
            links: Vec::new(),
            inspection: Default::default(),
            parameter_tables: Vec::new(),
            page: None,
            elsewhere: Vec::new(),
        }
    }

    /// Width and height, mm (a size of the user's as it is given,
    /// mitcad#1625).
    pub fn dimensions(&self) -> (f64, f64) {
        self.size.oriented(self.orientation)
    }

    pub fn view(&self, id: u32) -> Option<&DrawingView> {
        self.views.iter().find(|v| v.id == id)
    }

    pub fn view_index(&self, id: u32) -> Option<usize> {
        self.views.iter().position(|v| v.id == id)
    }

    /// The view and its ancestors, the view first; an ancestor may be on
    /// another sheet (mitcad#6961, [`DrawingSheet::known_view`]).
    pub(super) fn lineage(&self, id: u32) -> Result<Vec<&DrawingView>, String> {
        let mut out: Vec<&DrawingView> = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next {
            let view = self
                .known_view(id)
                .ok_or_else(|| format!("there is no view {id} on the sheet"))?;
            if out.iter().any(|v| v.id == id) {
                return Err(format!("view {id} is its own parent"));
            }
            out.push(view);
            next = view.kind.parent();
        }
        Ok(out)
    }

    /// The direction to the eye and the x axis of a view, as it is turned
    /// on the sheet (its `rotation`, mitcad#729).
    pub fn axes(&self, id: u32) -> Result<(Vec3, Vec3), String> {
        // A revolved cross-section lies on its parent as its parent is
        // turned (mitcad#3892): no turn of its own.
        let rotation = self
            .known_view(id)
            .filter(|v| !v.kind.is_revolved())
            .map_or(0.0, |v| v.rotation);
        self.own_axes(id).map(|axes| rotated_axes(axes, rotation))
    }

    /// A view's axes before its own rotation: those of its kind, after
    /// its parent's as turned (a view from a turned one turns with it).
    pub fn own_axes(&self, id: u32) -> Result<(Vec3, Vec3), String> {
        let view = self
            .known_view(id)
            .ok_or_else(|| format!("there is no view {id} on the sheet"))?;
        // A cycle cannot reach here: lineage refuses it first.
        self.lineage(id)?;
        Ok(match &view.kind {
            ViewKind::Base { direction } => direction.axes(),
            ViewKind::Projected { parent, side } => {
                side.axes(self.axes(*parent)?, self.projection_of(id))
            }
            ViewKind::Detail { parent, .. } => self.axes(*parent)?,
            ViewKind::Section {
                parent: Some(parent),
                normal,
                placement: SectionPlacement::Revolved,
                ..
            } => revolved_section_axes(*normal, self.axes(*parent)?).ok_or_else(|| {
                "a revolved cross-section needs its plane seen edge on in the view its line is drawn on"
                    .to_owned()
            })?,
            ViewKind::Section { parent, normal, .. } => match parent {
                Some(parent) => section_view_axes(*normal, self.axes(*parent)?),
                None => section_axes(*normal),
            },
            // Along its direction in its parent's plane (mitcad#5184).
            ViewKind::Auxiliary {
                parent, toward_eye, ..
            } => auxiliary_axes(*toward_eye, self.axes(*parent)?).ok_or_else(|| {
                "an auxiliary view looks along a direction square to its parent's".to_owned()
            })?,
        })
    }

    /// The direction on the sheet along which an auxiliary view is kept in
    /// line with its parent (mitcad#5184): its projection line, from the
    /// parent towards the side it stands on, a unit vector; None for other
    /// views, and for one not kept in line or turned on its own (Rotation
    /// frees it from its line, as it does a projected view) or whose parent
    /// is on another sheet (mitcad#6961).
    pub fn aligned_direction(&self, id: u32) -> Option<P2> {
        let view = self.view(id)?;
        if !view.aligned || view.rotation != 0.0 || self.parent_elsewhere(id).is_some() {
            return None;
        }
        self.auxiliary_side(id)
    }

    /// The side of its parent an auxiliary view stands on (mitcad#5184), a
    /// unit direction on the sheet: the side it looks from in third angle,
    /// the other side in first angle, as for a projected view. None for
    /// other views.
    pub fn auxiliary_side(&self, id: u32) -> Option<P2> {
        let ViewKind::Auxiliary {
            parent, toward_eye, ..
        } = &self.known_view(id)?.kind
        else {
            return None;
        };
        let d = auxiliary_sheet_direction(*toward_eye, self.axes(*parent).ok()?)?;
        Some(match self.projection_of(id) {
            Projection::ThirdAngle => d,
            Projection::FirstAngle => [-d[0], -d[1]],
        })
    }

    /// Where a revolved cross-section's anchor (its plane's origin, on the
    /// axis it is turned about) lies in its parent's view coordinates
    /// (mitcad#3892): the parent's sheet point of it is the section's
    /// place. None for other views.
    pub fn revolved_anchor_on_parent(&self, id: u32) -> Option<(u32, P2)> {
        let view = self.view(id)?;
        if self.parent_elsewhere(id).is_some() {
            return None;
        }
        let ViewKind::Section {
            parent: Some(parent),
            origin,
            placement: SectionPlacement::Revolved,
            ..
        } = &view.kind
        else {
            return None;
        };
        let (e, x) = self.axes(*parent).ok()?;
        let y = cross(e, x);
        Some((*parent, [dot(*origin, x), dot(*origin, y)]))
    }

    /// A view's scale as an architectural scale (mitcad#5022), `5/8" =
    /// 1'-0"`: its own notation while that reads as its own scale; a view
    /// that takes its parent's scale (a projected view, a section, a
    /// revolved cross-section) takes its parent's notation too. None for a
    /// ratio, and for a detail that takes twice its parent's.
    pub fn scale_notation(&self, id: u32) -> Option<String> {
        let view = self.known_view(id)?;
        if let ViewKind::Section {
            parent: Some(parent),
            placement: SectionPlacement::Revolved,
            ..
        } = &view.kind
            && *parent != id
        {
            return self.scale_notation(*parent);
        }
        // At the sheet's scale (mitcad#6965): its notation too.
        if let Some(title) = self.followed_view(view) {
            return self.scale_notation(title);
        }
        if let Some(scale) = view.scale {
            let (read, text) = super::parse_architectural_scale(view.scale_notation.as_deref()?)?;
            return ((read - scale).abs() <= 1e-9 * read.max(scale)).then_some(text);
        }
        match &view.kind {
            ViewKind::Base { .. } | ViewKind::Detail { .. } => None,
            kind => kind.parent().and_then(|p| self.scale_notation(p)),
        }
    }

    /// A view's scale as the drawing writes it (mitcad#5022): its
    /// architectural scale where it has one, else ISO 5455's ratio
    /// (`1:2`).
    pub fn scale_text(&self, id: u32) -> String {
        self.scale_notation(id)
            .unwrap_or_else(|| super::scale_text(self.scale(id)))
    }

    /// The view whose scale the title block gives: the first base view,
    /// else the first view.
    pub fn title_scale_view(&self) -> Option<&DrawingView> {
        self.views
            .iter()
            .find(|v| matches!(v.kind, ViewKind::Base { .. }))
            .or(self.views.first())
    }

    /// The sheet's scale: its title-scale view's (what the title block's
    /// `{scale}` gives), on a sheet without views the one chosen for it
    /// (mitcad#8198); None when there is neither.
    pub fn sheet_scale(&self) -> Option<f64> {
        match self.title_scale_view() {
            Some(v) => Some(self.scale(v.id)),
            None => self.chosen_scale.as_ref().map(|c| c.scale),
        }
    }

    /// The sheet's scale as an architectural scale (mitcad#5022), where it
    /// was chosen as one: of what [`Self::sheet_scale`] takes it from.
    pub fn sheet_scale_notation(&self) -> Option<String> {
        match self.title_scale_view() {
            Some(v) => self.scale_notation(v.id),
            None => self.chosen_scale.as_ref()?.read_notation(),
        }
    }

    /// The scale chosen for the sheet while it has no base view
    /// (mitcad#8198): the one its first base view starts at.
    pub fn first_base_scale(&self) -> Option<&SheetScale> {
        let based = self
            .views
            .iter()
            .any(|v| matches!(v.kind, ViewKind::Base { .. }));
        self.chosen_scale.as_ref().filter(|_| !based)
    }

    /// Chooses the sheet's scale (mitcad#8198): kept for an empty sheet's
    /// first base view, and given to the view whose scale is the sheet's
    /// where there is one; the views that follow it take it when the sheet
    /// is settled, those at a scale of their own keep theirs.
    pub fn choose_scale(&mut self, chosen: SheetScale) -> Result<(), String> {
        if let Some(title) = self.title_scale_view().map(|v| v.id) {
            let view = self
                .views
                .iter_mut()
                .find(|v| v.id == title)
                .expect("the sheet's own view");
            if view.kind.is_revolved() {
                return Err("a revolved cross-section is drawn at its parent's scale".to_owned());
            }
            view.sheet_scale = false;
            if let Some(Subject::ModelSpace { scale, .. }) = &mut view.subject {
                *scale = chosen.scale;
            } else {
                view.scale = Some(chosen.scale);
                view.scale_notation.clone_from(&chosen.notation);
            }
        }
        self.chosen_scale = Some(chosen);
        Ok(())
    }

    /// The sheet's scale for a base view about to be added (mitcad#6965):
    /// its first base view's, else the one chosen for the sheet
    /// (mitcad#8198); None when it has neither, so that the new one becomes
    /// the title-scale view at a scale of its own.
    pub fn sheet_scale_for_base(&self) -> Option<f64> {
        self.title_scale_view()
            .filter(|v| matches!(v.kind, ViewKind::Base { .. }))
            .map(|v| self.scale(v.id))
            .or_else(|| self.first_base_scale().map(|c| c.scale))
    }

    /// The title-scale view `view` follows (mitcad#6965); None when it does
    /// not follow the sheet's scale, is the title-scale view itself or lies
    /// revolved on its parent. That view never follows another, so this
    /// goes one step only.
    fn followed_view(&self, view: &DrawingView) -> Option<u32> {
        if !view.sheet_scale || view.kind.is_revolved() {
            return None;
        }
        self.title_scale_view()
            .map(|title| title.id)
            .filter(|title| *title != view.id)
    }

    /// Whether a view is at the sheet's scale and changes with it
    /// (mitcad#6965).
    pub fn follows_sheet_scale(&self, id: u32) -> bool {
        self.view(id)
            .is_some_and(|v| self.followed_view(v).is_some())
    }

    /// Whether a view can take the sheet's scale (mitcad#6965), else why
    /// not, in words: not the title-scale view, whose scale it is, nor a
    /// revolved cross-section, which is at its parent's.
    pub fn check_sheet_scale(&self, id: u32) -> Result<(), String> {
        let Some(view) = self.view(id) else {
            return Err("the view is gone from the sheet".to_owned());
        };
        if view.kind.is_revolved() {
            return Err("a revolved cross-section is drawn at its parent's scale".to_owned());
        }
        if self.title_scale_view().is_none_or(|title| title.id == id) {
            return Err(
                "the sheet's scale is this view's own scale: choose a scale for it".to_owned(),
            );
        }
        Ok(())
    }

    /// Writes the sheet's scale into the views that follow it
    /// (mitcad#6965), and leaves the title-scale view, if it followed
    /// another until now (that one deleted), the scale it had as its own.
    pub fn settle_sheet_scale(&mut self) {
        let Some(title) = self.title_scale_view().map(|v| v.id) else {
            return;
        };
        let scale = self.scale(title);
        let notation = self.scale_notation(title);
        for view in self.views.iter_mut().filter(|v| v.sheet_scale) {
            if view.id == title {
                view.sheet_scale = false;
            } else if let Some(Subject::ModelSpace { scale: own, .. }) = &mut view.subject {
                *own = scale;
                view.scale = None;
                view.scale_notation = None;
            } else {
                view.scale = Some(scale);
                view.scale_notation.clone_from(&notation);
            }
        }
        // The one chosen for the sheet keeps up with it (mitcad#8198).
        if let Some(chosen) = &mut self.chosen_scale {
            *chosen = SheetScale { scale, notation };
        }
    }

    /// Whether [`Self::settle_sheet_scale`] would change anything: a sheet
    /// already settled is not copied to change it (mitcad#4828).
    pub(super) fn sheet_scale_unsettled(&self) -> bool {
        if self.chosen_scale.is_none() && !self.views.iter().any(|v| v.sheet_scale) {
            return false;
        }
        let Some(title) = self.title_scale_view().map(|v| v.id) else {
            return false;
        };
        let scale = self.scale(title);
        let notation = self.scale_notation(title);
        if self
            .chosen_scale
            .as_ref()
            .is_some_and(|c| c.scale != scale || c.notation != notation)
        {
            return true;
        }
        self.views.iter().filter(|v| v.sheet_scale).any(|view| {
            view.id == title
                || match view.subject.as_ref().and_then(Subject::model_space) {
                    Some((_, own, _)) => own != scale || view.scale.is_some(),
                    None => view.scale != Some(scale) || view.scale_notation != notation,
                }
        })
    }

    /// Whether a view is drawn at another scale than the sheet's
    /// (mitcad#6965), its scale then written under it: compared as numbers,
    /// two that a drawing writes as the same ratio counted as equal.
    pub fn off_sheet_scale(&self, id: u32) -> bool {
        let Some(sheet) = self.sheet_scale() else {
            return false;
        };
        let own = self.scale(id);
        (own - sheet).abs() > 1e-6 * own.abs().max(sheet.abs())
            && super::scale_text(own) != super::scale_text(sheet)
    }

    /// A view's scale: its own, the sheet's (mitcad#6965), or after its
    /// parent's.
    pub fn scale(&self, id: u32) -> f64 {
        let Some(view) = self.known_view(id) else {
            return 1.0;
        };
        // A revolved cross-section lies on its parent: at its scale
        // (mitcad#3892).
        if let ViewKind::Section {
            parent: Some(parent),
            placement: SectionPlacement::Revolved,
            ..
        } = &view.kind
            && *parent != id
        {
            return self.scale(*parent);
        }
        if let Some(title) = self.followed_view(view) {
            return self.scale(title);
        }
        if let Some(scale) = view.scale {
            return scale;
        }
        // A model space viewport's own (mitcad#4734).
        if let Some((_, scale, _)) = view.subject.as_ref().and_then(Subject::model_space) {
            return scale;
        }
        match &view.kind {
            ViewKind::Base { .. } => 1.0,
            ViewKind::Detail { parent, .. } => 2.0 * self.scale(*parent),
            kind => kind.parent().map_or(1.0, |p| self.scale(p)),
        }
    }

    /// A view's style: its own, or its parent's. An isometric view's Hidden
    /// Edges (mitcad#4116) is its own (or, for a detail of one, the view it
    /// enlarges), never its parent's, and on only where it was turned on
    /// since isometric views draw hidden edges
    /// ([`DrawingView::isometric_hidden_lines`]): new isometric views start
    /// with it off, and those of files written before read it off.
    pub fn style(&self, id: u32) -> ViewStyle {
        let Ok(views) = self.lineage(id) else {
            return ViewStyle::default();
        };
        let mut style = views.iter().find_map(|v| v.style).unwrap_or_default();
        if self.isometric(id) {
            // The view itself, its details' chain down to the view they
            // enlarge.
            let seen = views
                .iter()
                .position(|v| !matches!(v.kind, ViewKind::Detail { .. }))
                .map_or(views.len(), |i| i + 1);
            style.hidden_lines = views[..seen]
                .iter()
                .find(|v| v.style.is_some())
                .is_some_and(|v| {
                    v.isometric_hidden_lines && v.style.is_some_and(|s| s.hidden_lines)
                });
        }
        style
    }

    /// The hidden and tangent edges chosen per body that a view follows
    /// (mitcad#5158): those of the view its style is taken from (itself
    /// when its style is its own, else its parent's ...), so that a
    /// projected, section or detail view that takes its parent's style
    /// takes its body choices too. Empty for a view that is not there.
    pub fn body_edges(&self, id: u32) -> &[BodyEdges] {
        let Ok(views) = self.lineage(id) else {
            return &[];
        };
        views
            .iter()
            .find(|v| v.style.is_some())
            .or(views.last())
            .map_or(&[], |v| v.body_edges.as_slice())
    }

    /// Whether a body placed at `path` draws its hidden lines and its
    /// tangent lines in a view (mitcad#5158): of the view's body choices
    /// ([`DrawingSheet::body_edges`]) the closest that chooses each
    /// ([`BodyEdges::rank`]), else the view's own Hidden Edges and Tangent
    /// Edges ([`DrawingSheet::style`], with its isometric rule). A view that
    /// draws no hidden edges whatever its style
    /// ([`DrawingSheet::no_hidden_lines`]: a section) draws none of any
    /// body either.
    pub fn body_lines(&self, id: u32, body: BodyUid, path: &[OccurrenceUid]) -> (bool, bool) {
        let style = self.style(id);
        let choices = self.body_edges(id);
        let chosen = |of: fn(&BodyEdges) -> Option<bool>| {
            choices
                .iter()
                .filter_map(|c| Some((c.rank(body, path)?, of(c)?)))
                .min_by_key(|(rank, _)| *rank)
                .map(|(_, on)| on)
        };
        let hidden = self.no_hidden_lines(id).is_none()
            && chosen(|c| c.hidden).unwrap_or(style.hidden_lines);
        let tangent = chosen(|c| c.tangent).unwrap_or(style.tangent_edges);
        (hidden, tangent)
    }

    /// Whether a view is isometric (mitcad#729, mitcad#4116): its eye is
    /// an isometric view's however it is turned, or it is projected from a
    /// corner of its parent; a detail of one too. A section never is.
    pub fn isometric(&self, id: u32) -> bool {
        let Ok((toward_eye, _)) = self.axes(id) else {
            return false;
        };
        let Some(seen) = self.lineage(id).ok().and_then(|views| {
            views
                .into_iter()
                .find(|v| !matches!(v.kind, ViewKind::Detail { .. }))
        }) else {
            return false;
        };
        is_isometric(toward_eye, seen)
    }

    /// Marks a view whose own style was just given (mitcad#4116): its
    /// Hidden Edges counts while it is isometric when it is on
    /// ([`DrawingView::isometric_hidden_lines`]). Set only for an isometric
    /// view, so that the files of other views stay as they were.
    pub fn mark_isometric_hidden_lines(&mut self, id: u32) {
        let on = self.isometric(id);
        if let Some(view) = self.views.iter_mut().find(|v| v.id == id) {
            view.isometric_hidden_lines = on && view.style.is_some_and(|s| s.hidden_lines);
        }
    }

    /// Whether a view just added starts with its thread symbols on
    /// (mitcad#4690): off for a pictorial view, one that is isometric
    /// ([`Self::isometric`]) or shaded ([`Self::style`]), on for the
    /// others. Worked out once, when it is added: a later style or
    /// orientation leaves its choice as it is.
    pub fn thread_symbols_at_start(&self, id: u32) -> bool {
        !(self.isometric(id) || self.style(id).shaded)
    }

    /// The subject of a view: its base view's.
    pub fn subject(&self, id: u32) -> Subject {
        match self.lineage(id) {
            Ok(views) => views
                .last()
                .and_then(|v| v.subject.clone())
                .unwrap_or_default(),
            Err(_) => Subject::default(),
        }
    }

    /// Whether a view can hide bodies and components of its own
    /// (mitcad#6258): any view of the model; not one of a body's Flat
    /// Pattern, which is one body, nor one of the model space.
    pub fn hides_placements(&self, id: u32) -> bool {
        self.view(id).is_some()
            && !matches!(
                self.subject(id),
                Subject::FlatPattern { .. } | Subject::ModelSpace { .. }
            )
    }

    /// The view whose subject a view shows (mitcad#3649): its base view,
    /// or a section without a parent; itself for those.
    pub fn subject_view(&self, id: u32) -> Option<u32> {
        self.lineage(id).ok()?.last().map(|v| v.id)
    }

    /// The explode view a view shows its subject in (mitcad#2113): its base
    /// view's.
    pub fn explode(&self, id: u32) -> Option<String> {
        self.lineage(id)
            .ok()?
            .last()
            .and_then(|v| v.explode.clone())
    }

    /// The one step of its explode view a view shows (mitcad#7285), by its
    /// identity: its base view's.
    pub fn explode_step(&self, id: u32) -> Option<u32> {
        self.lineage(id)
            .ok()?
            .last()
            .filter(|v| v.explode.is_some())
            .and_then(|v| v.explode_step_id)
    }

    /// The frame a view looks in (mitcad#3661): its base view's, as that
    /// view's subject allows ([`ViewFrame::effective`]).
    pub fn frame(&self, id: u32) -> ViewFrame {
        self.lineage(id)
            .ok()
            .and_then(|views| views.last().copied())
            .map_or(ViewFrame::Assembly, |base| {
                base.frame
                    .effective(base.subject.as_ref().unwrap_or(&Subject::Design))
            })
    }

    /// A linked drawing view of the sheet (mitcad#3661).
    pub fn linked_view(&self, id: u32) -> Option<&LinkedView> {
        self.linked.iter().find(|l| l.id == id)
    }

    /// The point of a view's coordinates that lies at its place: the
    /// origin, or a detail's centre.
    pub fn anchor(&self, id: u32) -> P2 {
        match self.known_view(id).map(|v| &v.kind) {
            Some(ViewKind::Detail { center, .. }) => *center,
            // A revolved cross-section (mitcad#3892): its plane's origin,
            // on the axis it is turned about, which lies at its place.
            Some(ViewKind::Section {
                origin,
                placement: SectionPlacement::Revolved,
                ..
            }) => match self.axes(id) {
                Ok((e, x)) => [dot(*origin, x), dot(*origin, cross(e, x))],
                Err(_) => [0.0, 0.0],
            },
            _ => [0.0, 0.0],
        }
    }

    /// The views of this sheet that come from a view (its children, theirs,
    /// ...), in sheet order; the view, and those between, may be on other
    /// sheets (mitcad#6961; [`Drawing::views_from`] gives those of every
    /// sheet).
    pub fn dependents(&self, id: u32) -> Vec<u32> {
        self.coming_from(id, &|parent| self.known_view(parent))
    }

    /// The views that move with one on the sheet: those that come from it
    /// through views of this sheet alone. One made from a view on another
    /// sheet stays where it is (mitcad#6961).
    pub fn moving_along(&self, id: u32) -> Vec<u32> {
        self.coming_from(id, &|parent| self.view(parent))
    }

    /// The sheet's views whose line of parents, each found by `view_of`,
    /// reaches the view `id`.
    fn coming_from<'a>(
        &'a self,
        id: u32,
        view_of: &dyn Fn(u32) -> Option<&'a DrawingView>,
    ) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for view in &self.views {
            let mut next = view.kind.parent();
            let mut steps = 0;
            while let Some(parent) = next {
                if parent == id {
                    out.push(view.id);
                    break;
                }
                steps += 1;
                if steps > self.views.len() + self.elsewhere.len() {
                    break;
                }
                next = view_of(parent).and_then(|p| p.kind.parent());
            }
        }
        out
    }

    /// The sheet axis along which a view is kept in line with its parent
    /// (0: the same x, 1: the same y), if it is; never with a parent on
    /// another sheet (mitcad#6961), though its `aligned` stays as it was.
    pub fn aligned_axis(&self, id: u32) -> Option<usize> {
        let view = self.known_view(id)?;
        let sheet_of = |id: u32| self.view_elsewhere(id).map(|e| e.sheet);
        let apart = view
            .kind
            .parent()
            .is_some_and(|parent| sheet_of(parent) != sheet_of(id));
        if !view.aligned || apart {
            return None;
        }
        match &view.kind {
            // Turned on its own, it no longer shares an axis with its
            // parent (mitcad#729); one turned with its parent does.
            ViewKind::Projected { .. } if view.rotation != 0.0 => None,
            ViewKind::Projected { side, .. } => side.aligned_axis(),
            // Held on its parent's line in both (mitcad#3892).
            ViewKind::Section {
                placement: SectionPlacement::Revolved,
                ..
            } => None,
            ViewKind::Section {
                parent: Some(parent),
                ..
            } => {
                let (pe, px) = self.axes(*parent).ok()?;
                let (_, x) = self.axes(id).ok()?;
                let py = cross(pe, px);
                let y = cross(self.axes(id).ok()?.0, x);
                let same = |a: Vec3, b: Vec3| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9);
                if same(x, px) {
                    Some(0)
                } else if same(y, py) {
                    Some(1)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Whether a view can take its parent's breaks (mitcad#4712, Inherit
    /// Break): a projected view in line with its parent beside, above or
    /// below it, which shares a sheet axis with it and, along that axis,
    /// the coordinate of its own plane (both measured from the
    /// component's origin, whatever the projection method).
    pub fn can_inherit_breaks(&self, id: u32) -> bool {
        self.known_view(id)
            .is_some_and(|v| matches!(v.kind, ViewKind::Projected { .. }))
            && self.aligned_axis(id).is_some()
    }

    /// The sheet axis along which a view takes its parent's breaks
    /// (mitcad#4712), if it does: Inherit Break on and in line with its
    /// parent.
    pub fn inherited_break_axis(&self, id: u32) -> Option<usize> {
        let view = self.known_view(id)?;
        if view.inherit_breaks && self.can_inherit_breaks(id) {
            self.aligned_axis(id)
        } else {
            None
        }
    }

    /// A view's breaks as it is drawn (mitcad#4712): its own, and, where
    /// it takes its parent's ([`DrawingSheet::inherited_break_axis`]),
    /// its own along the other axis only and its parent's (as that one is
    /// drawn) across the shared one, which lie at the same coordinates of
    /// its plane.
    pub fn breaks(&self, id: u32) -> Vec<ViewBreak> {
        self.breaks_within(id, 0)
    }

    /// What a view takes of its parent's breaks (mitcad#4712): none unless
    /// it inherits them.
    pub fn inherited_breaks(&self, id: u32) -> Vec<ViewBreak> {
        let parent = self.view(id).and_then(|v| v.kind.parent());
        match (self.inherited_break_axis(id), parent) {
            (Some(k), Some(parent)) => self
                .breaks_within(parent, 1)
                .into_iter()
                .filter(|b| b.direction.axis() == k)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// [`DrawingSheet::breaks`] `depth` views down a chain of inheriting
    /// views, which ends at the sheet's number of views (no view is its
    /// own parent, but a broken file must not loop).
    fn breaks_within(&self, id: u32, depth: usize) -> Vec<ViewBreak> {
        let Some(view) = self.known_view(id) else {
            return Vec::new();
        };
        let (Some(k), Some(parent)) = (self.inherited_break_axis(id), view.kind.parent()) else {
            return view.breaks.clone();
        };
        let mut out: Vec<ViewBreak> = view
            .breaks
            .iter()
            .filter(|b| b.direction.axis() != k)
            .copied()
            .collect();
        if depth < self.views.len() + self.elsewhere.len() {
            out.extend(
                self.breaks_within(parent, depth + 1)
                    .into_iter()
                    .filter(|b| b.direction.axis() == k),
            );
        }
        out
    }

    /// Whether a view looks along a direction given as such: a base view
    /// whose `Given` direction is none of the standard views', or a detail
    /// of one (mitcad#722). Projected views, the presets and sections are
    /// not.
    pub fn along_a_given_direction(&self, id: u32) -> bool {
        let Ok(lineage) = self.lineage(id) else {
            return false;
        };
        lineage
            .into_iter()
            .find(|v| !matches!(v.kind, ViewKind::Detail { .. }))
            .is_some_and(|v| match (&v.kind, v.given_direction) {
                // As it was before it was converted (mitcad#6966).
                (_, Some(given)) => given,
                (
                    ViewKind::Base {
                        direction: ViewDirection::Given { toward_eye, x_axis },
                    },
                    None,
                ) => StandardView::of_axes(*toward_eye, *x_axis).is_none(),
                _ => false,
            })
    }

    /// Whether the section a view shows is hatched: its own when it is one,
    /// else the nearest it is made from; true when there is none.
    pub fn section_hatch(&self, id: u32) -> bool {
        self.lineage(id)
            .ok()
            .and_then(|views| {
                views.into_iter().find_map(|v| match &v.kind {
                    ViewKind::Section { hatch, .. } => Some(*hatch),
                    _ => None,
                })
            })
            .unwrap_or(true)
    }

    /// Why a view draws no hidden edges whatever its style's Hidden Edges
    /// (mitcad#2447): a section never does, and a detail of one neither.
    /// None when the style decides, as for an isometric view since
    /// mitcad#4116.
    pub fn no_hidden_lines(&self, id: u32) -> Option<NoHiddenLines> {
        let seen = self
            .lineage(id)
            .ok()?
            .into_iter()
            .find(|v| !matches!(v.kind, ViewKind::Detail { .. }))?;
        no_hidden_lines(seen)
    }

    /// The view spec of a view in its own style: a section's with its
    /// plane, a detail's as the view it enlarges looks (a detail of a
    /// section is cut by the section's plane).
    pub fn spec(&self, id: u32) -> Result<ViewSpec, String> {
        let (toward_eye, x_axis) = self.axes(id)?;
        let style = self.style(id);
        // The view a detail (of a detail ...) enlarges, or the view itself.
        let seen = self
            .lineage(id)?
            .into_iter()
            .find(|v| !matches!(v.kind, ViewKind::Detail { .. }))
            .ok_or_else(|| format!("view {id} enlarges no view"))?;
        // A cutting line of more than one leg (mitcad#3954): its legs.
        let mut section_path = None;
        let section = match &seen.kind {
            ViewKind::Section {
                parent,
                origin,
                normal,
                span,
                bounded,
                path,
                section_type,
                depth,
                ..
            } => {
                if let (Some(path), Some(parent)) = (path, parent) {
                    let (parent_eye, _) = self.axes(*parent)?;
                    section_path = Some(path.cut(*origin, *normal, parent_eye, *bounded)?);
                }
                // A section limited to its line: the strip of the plane
                // along the line on its parent (mitcad#2479), the line
                // running as `section_plane` measures `span`. A path has
                // its own ends.
                let bound = match (*bounded, parent, span) {
                    _ if section_path.is_some() => None,
                    (true, Some(parent), Some([from, to])) => {
                        let (parent_eye, _) = self.axes(*parent)?;
                        unit(cross(*normal, parent_eye)).map(|along| super::CutBound {
                            along,
                            from: *from,
                            to: *to,
                        })
                    }
                    _ => None,
                };
                Some(super::CutPlane {
                    origin: *origin,
                    normal: *normal,
                    bound,
                    // Only what lies in the plane (mitcad#3892).
                    cross_section: *section_type == SectionType::CrossSection,
                    // How far behind the cut it shows (mitcad#6983); a
                    // cross-section shows nothing there.
                    depth: depth.filter(|_| section_type.is_view()),
                })
            }
            _ => None,
        };
        // The local sections of the view it shows (mitcad#3519): its own,
        // or those of the view a detail enlarges.
        let local = if section.is_none() {
            seen.local_sections.iter().map(LocalSection::cut).collect()
        } else {
            Vec::new()
        };
        let no_hidden = no_hidden_lines(seen);
        Ok(ViewSpec {
            toward_eye,
            x_axis,
            hidden: style.hidden_lines && no_hidden.is_none(),
            smooth: style.tangent_edges,
            exact: !style.polygonal,
            quick: true,
            section,
            deflection: 0.01,
            // The quick path's lines follow the view's scale (mitcad#1671).
            scale: Some(self.scale(id)),
            // The bodies it leaves whole are chosen where the bodies it
            // shows are known (mitcad#3135).
            uncut: Vec::new(),
            local,
            section_path,
        })
    }

    /// A view's label as the sheet draws it: the user's as typed, else its
    /// default ([`Self::named_label`]) with its scale where that is not the
    /// sheet's (mitcad#6965): `SECTION A-A (1:2)`, `VIEW A (1:2)`, and
    /// `SCALE 1:2` for a view its kind gives no label. A detail's says its
    /// scale always; a revolved cross-section has none, nor have the
    /// pictures of assembly instructions (mitcad#7285), whose pages say
    /// what is to be known of their scale.
    pub fn label(&self, id: u32) -> Option<String> {
        self.label_with(id, self.named_label(id))
    }

    /// [`Self::label`] of a view called `named`.
    fn label_with(&self, id: u32, named: Option<String>) -> Option<String> {
        let view = self.view(id)?;
        let picture = self.page.as_ref().is_some_and(|page| page.made_view(id));
        if view.label.is_some()
            || picture
            || matches!(view.kind, ViewKind::Detail { .. })
            || view.kind.is_revolved()
            || !self.off_sheet_scale(id)
        {
            return named;
        }
        let scale = self.scale_text(id);
        Some(match named {
            Some(name) => format!("{name} ({scale})"),
            None => format!("SCALE {scale}"),
        })
    }

    /// What a view is called by: the user's label, else a section's, a
    /// detail's or an auxiliary view's default one, without the scale
    /// [`Self::label`] adds where it is not the sheet's. The default one of a
    /// view whose parent is on another sheet names that sheet (mitcad#6961,
    /// [`super::elsewhere::sheet_reference`]).
    pub fn named_label(&self, id: u32) -> Option<String> {
        let reference = self.parent_elsewhere(id).map(|p| p.reference.as_str());
        self.named_with(id, reference.unwrap_or_default())
    }

    /// [`Self::named_label`] with `reference` as the sheet its default label
    /// names; none when empty.
    fn named_with(&self, id: u32, reference: &str) -> Option<String> {
        let view = self.view(id)?;
        if let Some(label) = &view.label {
            return Some(label.clone());
        }
        let label = match &view.kind {
            // A revolved cross-section lies on its line: no label
            // (mitcad#3892).
            ViewKind::Section {
                placement: SectionPlacement::Revolved,
                ..
            } => None,
            ViewKind::Section { letter, .. } => Some(format!("SECTION {letter}-{letter}")),
            ViewKind::Detail { letter, .. } => {
                Some(format!("DETAIL {letter} ({})", self.scale_text(id)))
            }
            // Named by its viewing arrow's letter (mitcad#5184).
            ViewKind::Auxiliary { letter, .. } => Some(format!("VIEW {letter}")),
            _ => None,
        }?;
        Some(if reference.is_empty() {
            label
        } else {
            format!("{label} {reference}")
        })
    }

    /// The zones its template marks on its frame (mitcad#6959); None while
    /// it marks none.
    pub fn zone_grid(&self) -> Option<super::zones::ZoneGrid> {
        let (width, height) = self.dimensions();
        super::zones::ZoneGrid::of(self.template.as_ref()?, self.size, width, height)
    }

    /// The zone a place on the sheet is in, `A2` (mitcad#7074): the field
    /// its frame marks there, or while it marks none the field of the whole
    /// sheet by the same rule.
    pub fn zone_at(&self, at: P2) -> String {
        self.zone_grid()
            .unwrap_or_else(|| {
                let (width, height) = self.dimensions();
                super::zones::ZoneGrid::of_sheet(self.size, width, height)
            })
            .zone(at)
    }

    /// [`DrawingSheet::label`] as the drawing writes it (mitcad#4118): its
    /// scale with the drawing's decimal separator; a label of the user's as
    /// typed.
    pub fn label_in(&self, id: u32, separator: super::DecimalSeparator) -> Option<String> {
        let own = self.view(id)?.label.is_some();
        let label = self.label(id)?;
        Some(if own { label } else { separator.write(&label) })
    }

    /// [`DrawingSheet::label_in`] naming the zone its line or circle is in
    /// too (Show Zone in Label), with the sheet it is on. Beside its parent
    /// that is its own sheet, at `place` in the drawing (mitcad#6959), after
    /// the label; on another sheet its parent's, in the words of the
    /// drawing's standard and where the label names that sheet alone
    /// (mitcad#7114), after a label of the user's.
    pub fn label_in_zone(
        &self,
        id: u32,
        defaults: &DrawingDefaults,
        place: usize,
        zone: &str,
    ) -> Option<String> {
        let own = self.view(id)?.label.is_some();
        let reference = match self.parent_elsewhere(id) {
            Some(parent) => {
                let named = zone_reference(defaults.standard, parent.sheet, zone);
                if !own {
                    let label = self.label_with(id, self.named_with(id, &named))?;
                    return Some(defaults.decimal_separator.write(&label));
                }
                named
            }
            None => zone_reference(super::Standard::Iso, place, zone),
        };
        let label = self.label_in(id, defaults.decimal_separator)?;
        Some(format!("{label} {reference}"))
    }

    fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("a sheet needs a name".to_owned());
        }
        if let Some(units) = &self.units
            && super::Units::by_symbol(units).is_none()
        {
            return Err(format!("unknown length unit “{units}”"));
        }
        if let Some(template) = &self.template {
            template.check()?;
            let (width, height) = self.dimensions();
            template.fits(width, height)?;
        }
        if let Some(chosen) = &self.chosen_scale
            && !(chosen.scale.is_finite() && chosen.scale > 0.0)
        {
            return Err("a sheet's scale is a positive number".to_owned());
        }
        if let Some(page) = &self.page {
            page.check()?;
        }
        for (i, view) in self.views.iter().enumerate() {
            let at = format!("view {}", view.id);
            if view.id == 0 {
                return Err("view ids start from 1".to_owned());
            }
            if !view.place.iter().all(|v| v.is_finite()) {
                return Err(format!("{at}: its place is not a point"));
            }
            if let Some(scale) = view.scale
                && !(scale.is_finite() && scale > 0.0)
            {
                return Err(format!("{at}: a scale is a positive number"));
            }
            if let Some(parent) = view.kind.parent()
                && !self.views[..i].iter().any(|v| v.id == parent)
            {
                // Or a view of another sheet (mitcad#6961), whose own
                // parents do not lead back to it.
                if self.view_elsewhere(parent).is_none() {
                    return Err(format!(
                        "{at}: its parent {parent} is not an earlier view of the sheet"
                    ));
                }
                self.lineage(view.id).map_err(|e| format!("{at}: {e}"))?;
                if view.kind.is_revolved() {
                    return Err(format!(
                        "{at}: a revolved cross-section lies on its parent, on the same sheet"
                    ));
                }
            }
            if view.subject.is_some()
                && !matches!(
                    view.kind,
                    ViewKind::Base { .. } | ViewKind::Section { parent: None, .. }
                )
            {
                return Err(format!("{at}: only a base view has a subject"));
            }
            // A Display State's name (mitcad#5538).
            if let Some(Subject::DisplayState { name }) = &view.subject
                && name.trim().is_empty()
            {
                return Err(format!("{at}: the display state's name is empty"));
            }
            // A model space viewport (mitcad#4734): a base view, at its own
            // scale.
            if let Some((window, scale, frozen)) =
                view.subject.as_ref().and_then(Subject::model_space)
            {
                super::drafting_def::check_viewport(window, scale, frozen)
                    .map_err(|e| format!("{at}: {e}"))?;
                if !matches!(view.kind, ViewKind::Base { .. }) || view.scale.is_some() {
                    return Err(format!(
                        "{at}: a model space viewport is a base view at its window's scale"
                    ));
                }
            }
            // Of the drafting's views only details are made (mitcad#6960),
            // of a model space view or of a detail of one.
            if !matches!(view.kind, ViewKind::Base { .. } | ViewKind::Detail { .. })
                && view.kind.parent().is_some()
                && self.subject(view.id).model_space().is_some()
            {
                return Err(NO_VIEW_OF_DRAFTING.to_owned());
            }
            // A section's letters on its parent's line (mitcad#3466).
            // A detail's one letter beside its circle (mitcad#4635): the
            // first.
            // An auxiliary view's one letter behind its viewing arrow
            // (mitcad#5184): the first.
            if view.letter_offsets != [[0.0; 2]; 2] {
                let detail = matches!(view.kind, ViewKind::Detail { .. });
                let auxiliary = matches!(view.kind, ViewKind::Auxiliary { .. });
                if !detail && !auxiliary && !matches!(view.kind, ViewKind::Section { .. }) {
                    return Err(format!(
                        "{at}: only a section view has letters on a cutting line"
                    ));
                }
                if detail && view.letter_offsets[1] != [0.0; 2] {
                    return Err(format!("{at}: a detail has one letter"));
                }
                if auxiliary && view.letter_offsets[1] != [0.0; 2] {
                    return Err(format!("{at}: an auxiliary view has one letter"));
                }
                if !view.letter_offsets.iter().flatten().all(|v| v.is_finite()) {
                    return Err(format!("{at}: a letter's place is two numbers"));
                }
            }
            // A section's arrows moved along their end legs (mitcad#3954).
            // An auxiliary view's one viewing arrow moved along its
            // direction of sight (mitcad#5184): the first.
            if view.arrow_offsets != [0.0; 2] {
                let auxiliary = matches!(view.kind, ViewKind::Auxiliary { .. });
                if !auxiliary && !matches!(view.kind, ViewKind::Section { .. }) {
                    return Err(format!(
                        "{at}: only a section view has arrows on a cutting line"
                    ));
                }
                if auxiliary && view.arrow_offsets[1] != 0.0 {
                    return Err(format!("{at}: an auxiliary view has one viewing arrow"));
                }
                if !view
                    .arrow_offsets
                    .iter()
                    .all(|v| v.is_finite() && *v >= -ARROW_REACH - 1e-9)
                {
                    return Err(format!(
                        "{at}: a section's arrow stands at the end of its cut or beyond it"
                    ));
                }
            }
            if let Some(explode) = &view.explode {
                if !matches!(
                    view.kind,
                    ViewKind::Base { .. } | ViewKind::Section { parent: None, .. }
                ) {
                    return Err(format!(
                        "{at}: only a base view shows an explode view; the others show their base view's"
                    ));
                }
                if explode.trim().is_empty() {
                    return Err(format!("{at}: the explode view's name is empty"));
                }
            }
            if view.explode_step_id.is_some() && view.explode.is_none() {
                return Err(format!("{at}: a step is one of an explode view"));
            }
            // A Flat Pattern's view (mitcad#2280) is seen square on alone:
            // details of it, no views from its sides or cuts of it.
            if matches!(
                view.kind,
                ViewKind::Projected { .. }
                    | ViewKind::Auxiliary { .. }
                    | ViewKind::Section {
                        parent: Some(_),
                        ..
                    }
            ) && self.subject(view.id).flat_pattern().is_some()
            {
                return Err(format!(
                    "{at}: a Flat Pattern view has no projected, auxiliary or section views"
                ));
            }
            if matches!(
                (&view.kind, &view.subject),
                (
                    ViewKind::Section { parent: None, .. },
                    Some(Subject::FlatPattern { .. })
                )
            ) {
                return Err(format!("{at}: a Flat Pattern is shown by a base view"));
            }
            match &view.kind {
                ViewKind::Base { direction } => {
                    direction.check().map_err(|e| format!("{at}: {e}"))?;
                }
                ViewKind::Projected { .. } => {}
                ViewKind::Section {
                    parent,
                    origin,
                    normal,
                    span,
                    letter,
                    bounded,
                    path,
                    section_type,
                    placement,
                    depth,
                    ..
                } => {
                    if let Some(depth) = depth {
                        check_section_depth(*depth).map_err(|e| format!("{at}: {e}"))?;
                    }
                    // Revolved onto its line (mitcad#3892): a cross-section
                    // whose plane its parent sees edge on.
                    if *placement == SectionPlacement::Revolved {
                        if *section_type != SectionType::CrossSection {
                            return Err(format!(
                                "{at}: only a cross-section is revolved onto its line"
                            ));
                        }
                        let Some(parent) = parent else {
                            return Err(format!(
                                "{at}: a revolved cross-section has its line on a parent view"
                            ));
                        };
                        if let Ok(axes) = self.axes(*parent)
                            && revolved_section_axes(*normal, axes).is_none()
                        {
                            return Err(format!(
                                "{at}: a revolved cross-section needs its plane seen edge on in its parent"
                            ));
                        }
                    }
                    if *bounded && (parent.is_none() || span.is_none()) {
                        return Err(format!(
                            "{at}: a section limited to its line has its line on a parent view"
                        ));
                    }
                    // A cutting line of more than one leg (mitcad#3954) is
                    // drawn on its parent.
                    if let Some(path) = path {
                        // A removed cross-section is cut along it too
                        // (mitcad#4013): each leg's cut faces. A revolved
                        // one is turned about its line, which is straight
                        // (mitcad#3892).
                        if *placement == SectionPlacement::Revolved {
                            return Err(format!(
                                "{at}: a revolved cross-section is cut along a straight line, not one of more than one leg"
                            ));
                        }
                        let Some(parent) = parent else {
                            return Err(format!(
                                "{at}: a section line of more than one leg is drawn on a parent view"
                            ));
                        };
                        let (eye, _) = self.axes(*parent)?;
                        path.cut(*origin, *normal, eye, *bounded)
                            .map_err(|e| format!("{at}: {e}"))?;
                    }
                    let length = dot(*normal, *normal).sqrt();
                    if !(origin.iter().all(|v| v.is_finite()) && (length - 1.0).abs() < 1e-6) {
                        return Err(format!(
                            "{at}: a section's plane is a point and a unit normal"
                        ));
                    }
                    if parent.is_none() && view.scale.is_none() {
                        return Err(format!("{at}: a section without a parent needs a scale"));
                    }
                    if let Some([a, b]) = span
                        && !(a.is_finite() && b.is_finite() && a < b)
                    {
                        return Err(format!(
                            "{at}: a section line runs from one point to another"
                        ));
                    }
                    check_letter(letter).map_err(|e| format!("{at}: {e}"))?;
                }
                ViewKind::Detail {
                    center,
                    radius,
                    letter,
                    ..
                } => {
                    if !(center.iter().all(|v| v.is_finite())
                        && radius.is_finite()
                        && *radius > 0.0)
                    {
                        return Err(format!("{at}: a detail is a circle of some size"));
                    }
                    check_letter(letter).map_err(|e| format!("{at}: {e}"))?;
                }
                // Square to its parent's eye (mitcad#5184).
                ViewKind::Auxiliary {
                    parent,
                    origin,
                    toward_eye,
                    letter,
                } => {
                    let length = dot(*toward_eye, *toward_eye).sqrt();
                    if !(origin.iter().all(|v| v.is_finite()) && (length - 1.0).abs() < 1e-6) {
                        return Err(format!(
                            "{at}: an auxiliary view looks along a unit direction from a point"
                        ));
                    }
                    if let Ok(axes) = self.axes(*parent)
                        && auxiliary_axes(*toward_eye, axes).is_none()
                    {
                        return Err(format!(
                            "{at}: an auxiliary view looks along a direction square to its parent's"
                        ));
                    }
                    check_letter(letter).map_err(|e| format!("{at}: {e}"))?;
                }
            }
            for b in &view.breaks {
                if !(b.from.is_finite() && b.to.is_finite() && b.from < b.to) {
                    return Err(format!("{at}: a break runs from one place to another"));
                }
                if !(b.gap.is_finite() && b.gap >= 0.0) {
                    return Err(format!("{at}: a break's gap is not negative"));
                }
            }
            for annotation in &view.annotations {
                annotation.check().map_err(|e| format!("{at}: {e}"))?;
            }
            if !view.rotation.is_finite() {
                return Err(format!("{at}: its rotation is a number of degrees"));
            }
            // Only a base view keeps a frame (mitcad#3661); the others take
            // their base view's.
            if view.frame != ViewFrame::Assembly && !matches!(view.kind, ViewKind::Base { .. }) {
                return Err(format!(
                    "{at}: only a base view is oriented in a frame of its own"
                ));
            }
            if view.rotation != 0.0 && matches!(view.kind, ViewKind::Detail { .. }) {
                return Err(format!("{at}: a detail turns with its parent"));
            }
            for item in &view.sketch {
                item.check().map_err(|e| format!("{at}: {e}"))?;
            }
            // Its parametric sketches (mitcad#5811): each its own id.
            for (k, sketch) in view.sketches.iter().enumerate() {
                sketch.check().map_err(|e| format!("{at}: {e}"))?;
                if sketch.id == 0 || view.sketches[..k].iter().any(|s| s.id == sketch.id) {
                    return Err(format!("{at}: two of its sketches have one number"));
                }
            }
            for (k, line) in view.lines.iter().enumerate() {
                line.check().map_err(|e| format!("{at}: {e}"))?;
                if view.lines[..k].iter().any(|l| l.same_target(line)) {
                    return Err(crate::notice::FeatureError::new(format!(
                        "{} has two line styles",
                        line.target_words()
                    ))
                    .with_detail(format!("{at}: {} has two line styles", line.target_text()))
                    .text());
                }
            }
            // Automatic centre marks hidden one by one (mitcad#5933).
            for mark in &view.hidden_marks {
                mark.check().map_err(|e| format!("{at}: {e}"))?;
            }
            // What it alone hides (mitcad#6258).
            for hidden in &view.hidden_placements {
                hidden.check().map_err(|e| format!("{at}: {e}"))?;
            }
            // Hidden and tangent edges per body (mitcad#5158).
            for (k, choice) in view.body_edges.iter().enumerate() {
                choice.check().map_err(|e| format!("{at}: {e}"))?;
                if view.body_edges[..k].iter().any(|c| c.same_target(choice)) {
                    return Err(crate::notice::FeatureError::new(format!(
                        "{} has two choices of hidden and tangent edges",
                        choice.target_words()
                    ))
                    .with_detail(format!(
                        "{at}: {} has two choices of hidden and tangent edges",
                        choice.target_text()
                    ))
                    .text());
                }
            }
            // Local sections (mitcad#3519): in a base, projected or
            // auxiliary view (mitcad#5184), each closed and apart from the
            // others.
            if !view.local_sections.is_empty()
                && !matches!(
                    view.kind,
                    ViewKind::Base { .. } | ViewKind::Projected { .. } | ViewKind::Auxiliary { .. }
                )
            {
                return Err(format!(
                    "{at}: a local section is cut in a base, projected or auxiliary view"
                ));
            }
            for (k, local) in view.local_sections.iter().enumerate() {
                local.check().map_err(|e| format!("{at}: {e}"))?;
                // Its depth's reference (mitcad#3854) on another view.
                if local.depth_from.as_ref().is_some_and(|r| r.view == view.id) {
                    return Err(format!(
                        "{at}: a local section's depth is picked on another view, one that \
                         looks across it"
                    ));
                }
                if view.local_sections[..k].iter().any(|l| l.overlaps(local)) {
                    return Err(format!("{at}: its local sections overlap"));
                }
            }
            let mut along: Vec<&ViewBreak> = view.breaks.iter().collect();
            along.sort_by(|a, b| {
                (a.direction.axis(), a.from)
                    .partial_cmp(&(b.direction.axis(), b.from))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for pair in along.windows(2) {
                if pair[0].direction == pair[1].direction && pair[1].from < pair[0].to {
                    return Err(format!("{at}: its breaks overlap"));
                }
            }
        }
        for linked in &self.linked {
            linked.check()?;
        }
        for note in &self.notes {
            note.check()?;
        }
        for item in &self.legacy_sketch {
            check_sheet_item(item)?;
        }
        // Annotations of what is drawn on it (mitcad#5553).
        for drawn in &self.drawn_annotations {
            drawn.check()?;
        }
        // Its leaders and offsets between views (mitcad#5816).
        for link in &self.links {
            link.check()?;
        }
        // Its inspection items (mitcad#6963).
        self.inspection.check()?;
        // Its tables of the design's parameters (mitcad#8220).
        for table in &self.parameter_tables {
            table
                .check()
                .map_err(|e| format!("parameter table {}: {e}", table.id))?;
        }
        Ok(())
    }
}

/// Why a line or an arc a sheet kept itself (a file written before
/// mitcad#4734) cannot be kept, if it cannot.
pub(crate) fn check_sheet_item(item: &SketchItem) -> Result<(), String> {
    if matches!(item, SketchItem::Text { .. }) {
        return Err(format!(
            "text {}: a text on the sheet is one of its notes",
            item.id()
        ));
    }
    // What refers to the model, and a hatch, is in a view
    // (mitcad#3323).
    if matches!(item, SketchItem::Hatch { .. }) {
        return Err(format!("hatch {}: a hatch is drawn in a view", item.id()));
    }
    if item.refers() {
        return Err(format!(
            "{} {}: only one drawn in a view refers to the model",
            item.key(),
            item.id()
        ));
    }
    item.check()
}

fn check_letter(letter: &str) -> Result<(), String> {
    if letter.trim().is_empty() || letter.chars().any(char::is_whitespace) {
        Err("a section or detail is named by a letter".to_owned())
    } else {
        Ok(())
    }
}

/// Why a view draws no hidden edges whatever its style (mitcad#2447): the
/// `drawing` query's `no_hidden_lines`, which the application shows on the
/// view's Hidden Edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoHiddenLines {
    /// A section view: what is cut away is gone, the rest drawn as seen.
    /// (An isometric view was one too until mitcad#4116.)
    Section,
}

impl NoHiddenLines {
    pub fn key(self) -> &'static str {
        match self {
            NoHiddenLines::Section => "section",
        }
    }
}

/// [`DrawingSheet::no_hidden_lines`] of a view that shows `seen` (itself,
/// or the view a detail enlarges).
fn no_hidden_lines(seen: &DrawingView) -> Option<NoHiddenLines> {
    match &seen.kind {
        ViewKind::Section { .. } => Some(NoHiddenLines::Section),
        _ => None,
    }
}

/// [`DrawingSheet::isometric`] of a view looking towards `toward_eye` that
/// shows `seen` (itself, or the view a detail enlarges): an isometric eye
/// however the view is turned (mitcad#729), or a projection from a corner
/// of its parent; never a section.
fn is_isometric(toward_eye: Vec3, seen: &DrawingView) -> bool {
    match &seen.kind {
        ViewKind::Section { .. } => false,
        ViewKind::Projected { side, .. } if side.is_corner() => true,
        _ => StandardView::isometric_eye(toward_eye),
    }
}

/// The axes of a section view drawn from a parent: in line with the
/// parent where the plane holds the parent's y axis (a side view of the
/// cut) or its x axis (a view from above or below), else the plane's own
/// ([`section_axes`]).
pub fn section_view_axes(normal: Vec3, parent: (Vec3, Vec3)) -> (Vec3, Vec3) {
    let (pe, px) = parent;
    let py = cross(pe, px);
    if dot(normal, py).abs() < 1e-9 {
        // y' = py, the eye along the normal: x' = y' x eye.
        (normal, cross(py, normal))
    } else if dot(normal, px).abs() < 1e-9 {
        (normal, px)
    } else {
        section_axes(normal)
    }
}

/// The plane of a section line drawn on a view: through the line and the
/// view's direction, its normal turned a quarter to the left of the line
/// (`flip`: to the right), so that the view looks the way the arrows point.
/// Returns the origin, the unit normal and the line's span from the
/// origin's projection along `normal x toward_eye` (as the section line is
/// drawn), or None for a line of no length.
pub fn section_plane(spec: &ViewSpec, a: P2, b: P2, flip: bool) -> Option<(Vec3, Vec3, [f64; 2])> {
    let x = spec.x_axis;
    let y = spec.y_axis();
    let point = |p: P2| {
        [
            p[0] * x[0] + p[1] * y[0],
            p[0] * x[1] + p[1] * y[1],
            p[0] * x[2] + p[1] * y[2],
        ]
    };
    let (pa, pb) = (point(a), point(b));
    let along = unit([pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]])?;
    let mut normal = unit(cross(spec.toward_eye, along))?;
    if flip {
        normal = normal.map(|v| -v);
    }
    let line = cross(normal, spec.toward_eye);
    let t = |p: Vec3| dot([p[0] - pa[0], p[1] - pa[1], p[2] - pa[2]], line);
    let (ta, tb) = (t(pa), t(pb));
    Some((pa, normal, [ta.min(tb), ta.max(tb)]))
}

/// A view of a linked design's own drawing placed on a sheet (mitcad#3661,
/// *Insert Drawing View…*): the view, its dimensions and annotations stay
/// defined in that design, in its coordinates and with its own picks, and
/// are drawn from its file as it is now, so that edits saved there show
/// here. The sheet keeps only which view it is, where it lies and at what
/// scale.
///
/// The design is found by the linked component that holds it (`component`,
/// so that a link pointed at another file follows) or else by its link's
/// path (`source`); the drawing by its id (`D3`) and the view by its id in
/// that drawing, so that renamed or same-named drawings and views are told
/// apart. A design, drawing or view that is gone keeps the placement, drawn
/// as a box with the reason, to be put right or deleted.
///
/// A view of a design that uses this one (`containing`, mitcad#5815: the
/// assembly a Drawing Only design's schematic is for) is found by `source`
/// alone, the design's file relative to this design's folder; this design
/// keeps no link to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedView {
    /// Unique among the drawing's views and linked views, from 1.
    pub id: u32,
    /// The linked component that holds the design; left out, as in a view
    /// copied from another design with its component (mitcad#6487), the
    /// design is found by `source` alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<ComponentUid>,
    /// The design is one that uses this design (mitcad#5815), not one
    /// linked here: `source` is its file, read only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub containing: bool,
    /// The linked design's file as its link saved it when the view was
    /// placed (relative to this design's folder).
    pub source: String,
    /// The drawing in that design, and the view in it.
    pub drawing: DrawingUid,
    pub view: u32,
    /// Where the view's anchor lies on this sheet (mm): its place in its
    /// own drawing is moved here.
    pub place: P2,
    /// Sheet millimetres per model millimetre here; left out, the view's
    /// own scale in its drawing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// Its own scale as an architectural scale (mitcad#5188, as a
    /// [`DrawingView::scale_notation`]), when it was chosen or typed so:
    /// `5/8" = 1'-0"`, written in place of `1:19.2`. Kept only while it
    /// reads as its own `scale`; a ratio chosen after it writes the ratio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_notation: Option<String>,
    /// The drawing's name and the view's label when it was placed: what a
    /// view that is gone is called.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Hidden on the sheet, as a view can be (mitcad#2620).
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
}

impl LinkedView {
    /// Why it cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        let at = format!("view {}", self.id);
        if self.id == 0 {
            return Err("view ids start from 1".to_owned());
        }
        if self.source.trim().is_empty() {
            return Err(format!("{at}: its linked design has no file"));
        }
        if self.view == 0 {
            return Err(format!("{at}: the linked drawing's view ids start from 1"));
        }
        if !self.place.iter().all(|v| v.is_finite()) {
            return Err(format!("{at}: its place is not a point"));
        }
        if let Some(scale) = self.scale
            && !(scale.is_finite() && scale > 0.0)
        {
            return Err(format!("{at}: a scale is a positive number"));
        }
        Ok(())
    }

    /// Its own scale as an architectural scale (mitcad#5188), `5/8" =
    /// 1'-0"`: its notation while that reads as its own scale; None for a
    /// ratio, for its own drawing's scale and for a notation that no
    /// longer matches.
    pub fn scale_notation_text(&self) -> Option<String> {
        let scale = self.scale?;
        let (read, text) = super::parse_architectural_scale(self.scale_notation.as_deref()?)?;
        ((read - scale).abs() <= 1e-9 * read.max(scale)).then_some(text)
    }

    /// What it is called in words: its name as kept (its drawing's name
    /// and its view's label when it was placed), else what it is.
    pub fn label(&self) -> String {
        if self.name.is_empty() {
            "the linked drawing view".to_owned()
        } else {
            self.name.clone()
        }
    }
}
