// SPDX-License-Identifier: MIT
//! Drawings (mitcad#471) as the model keeps them: the definitions a design
//! file stores and the options of the `export_drawing` command
//! (reference/drawing-views.md), below the drawing crate.
//!
//! The kernel projects the views ([`crate::Kernel::project_view`]) and
//! finds the round holes ([`crate::Kernel::round_holes`]); the drawing crate
//! (`mitcad-model-drawing`, mitcad#777) lays them out on the sheet and
//! writes the files without any geometry library. Lengths on the sheet are
//! millimetres of paper; lengths of the model are millimetres too, shown in
//! the drawing's unit.
//!
//! Drawings kept in the design (mitcad#707) are definitions only
//! ([`def`]): sheets and their views, each placed on its sheet with its
//! scale, style and subject, their annotations ([`annotate_def`]), tables
//! ([`tables_def`]), template and revisions ([`template_def`]). Their lines
//! are projected again from the model whenever they are asked for
//! (`model-api/src/drawings.rs`).

pub mod def;
// The stored parts of annotations, tables and templates (mitcad#777).
pub mod annotate_def;
pub use mitcad_model_leaves::drawing::tables_def;
pub mod template_def;
// Cut sheets: flat parts at 1:1 for cutting (mitcad#853).
pub mod cut_sheet_def;
pub mod saw_plan_def;
// Parameters in a drawing's texts, `{param:Length}` (mitcad#2483).
pub mod parameter_text;
// Section hatching chosen per body or occurrence (mitcad#3135).
pub use mitcad_model_leaves::drawing::hatch_def;
// A local section's freehand, spline and sketched boundaries (mitcad#3589).
pub mod local_boundary;
// What a base view's recorded bodies stand for, to tell when it is out of
// date (mitcad#3649).
pub mod review_def;

// Default sheet names numbered again in the sheets' order (mitcad#3650).
pub mod sheet_names;
// A sheet duplicated, and a group of a sheet's items copied and pasted
// (mitcad#3651).
pub mod sheet_copy;
// Edge break symbols, ISO 13715 (mitcad#3793).
pub use mitcad_model_leaves::drawing::edge_break_def;
// Offset and angled sections: cutting lines of more than one leg
// (mitcad#3954).
pub mod section_path;
// The document's drawings held shared, copied on write (mitcad#4731).
pub mod shared;
// Bold, Italic and Underline of drawn texts, and custom tables filled by
// hand on a sheet (mitcad#5430).
pub use mitcad_model_leaves::drawing::custom_table_def;
pub use mitcad_model_leaves::drawing::text_style;
// Annotations of what is drawn on the sheet (mitcad#5553).
pub mod drawn_def;
// Inspection balloons, fiducials and inspection tables (mitcad#6963).
pub mod inspection_def;
// 2D drafting (mitcad#4734): a drawing's model space, its sheets' paper
// spaces and model space viewports.
pub mod drafting_def;
// The paper space frames of a sheet's model space views, a frame hidden
// (mitcad#5813).
pub mod view_frames_def;
// Parametric sketches under a drawing view (mitcad#5811).
pub mod view_sketch_def;
// Leaders and offsets between a sheet's views (mitcad#5816).
pub mod view_link_def;
// A projected view made a base view and the other way (mitcad#6966).
pub mod convert_view_def;
// Every place where a drawing names the model (mitcad#6460).
pub(crate) mod model_refs;
// The model space views counted on their own (mitcad#6105).
mod view_numbers;
// The drafted lines, arcs and circles a model space view shows, for the
// drawing sketches on it (mitcad#6831).
mod view_drafting_def;
// The design's parameters and tables that a drawing's texts and drawing
// sketches read, renamed and in a copy (mitcad#6731).
mod design_names;
// The zones a sheet's frame is marked with, and the zone of a place on it
// (mitcad#6959).
pub mod zones;
// Where a model space view shows the model space on its sheet, turned with
// the view (mitcad#6837).
pub mod model_space_look;
// Views on other sheets than the views they are made from, and views moved
// to another sheet (mitcad#6961).
pub mod elsewhere;
// What views of the model space show, their details too (mitcad#6960).
pub mod model_space_detail;
// Assembly instructions made from an exploded view (mitcad#7285).
pub mod instructions_def;
// A page of the Notebook on a sheet (mitcad#8137).
pub mod notebook_page_def;
// A table of the design's parameters on a sheet (mitcad#8220).
pub mod parameter_table_def;
pub use mitcad_model_base::drawing_view::{AlignedCut, AlignedLeg, CutPath, OffsetLeg};
// What each leg of a section's line shows (mitcad#6999).
pub use mitcad_model_base::section_legs::{
    LegPart, Weights, point_enters, segment_enters, segment_pieces, triangle_enters,
    triangle_pieces,
};

use serde::{Deserialize, Serialize};

use crate::datum::Vec3;

// What the kernel works out: the projected views and round holes, below
// the model (mitcad#777).
pub use mitcad_model_base::drawing_view::{
    CutBound, CutFace, CutPlane, LocalCut, P2, RoundHole, ViewCurve, ViewEdge, ViewEdgeKind,
    ViewProjection, ViewSpec, ViewSpline, polygon_contains,
};
// A local section's boundary sides (mitcad#3589).
pub use mitcad_model_base::drawing_view::{BoundarySide, boundary_outline};
// Mirrored with a Flat Pattern view seen from the other side (mitcad#4827).
pub use mitcad_model_base::drawing_view::{mirrored_angle, mirrored_point};

// --- The command's options --------------------------------------------------

/// The sheet sizes: ISO 216 A4 to A0 and ANSI A to E (`ANSI_A`, …),
/// width and height in millimetres in landscape, or a size of the user's
/// (mitcad#1625).
///
/// In files and commands a named size is its name (`"A3"`), a size of the
/// user's `{"width": 500, "height": 300}` in mm.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SheetSize {
    #[default]
    A4,
    A3,
    A2,
    A1,
    A0,
    AnsiA,
    AnsiB,
    AnsiC,
    AnsiD,
    AnsiE,
    /// A size of the user's: the sheet's width and height (mm) as it lies,
    /// so a sheet of it has no orientation of its own (mitcad#1625).
    Custom {
        width: f64,
        height: f64,
    },
}

/// The smallest and the largest side of a sheet of the user's, mm.
pub const CUSTOM_SHEET_MIN: f64 = 10.0;
pub const CUSTOM_SHEET_MAX: f64 = 10_000.0;

impl SheetSize {
    /// The named sizes.
    pub const ALL: [Self; 10] = [
        Self::A4,
        Self::A3,
        Self::A2,
        Self::A1,
        Self::A0,
        Self::AnsiA,
        Self::AnsiB,
        Self::AnsiC,
        Self::AnsiD,
        Self::AnsiE,
    ];

    /// A size of the user's, or why it is none: each side 10 to 10 000 mm.
    pub fn custom(width: f64, height: f64) -> Result<Self, String> {
        let side = |v: f64| v.is_finite() && (CUSTOM_SHEET_MIN..=CUSTOM_SHEET_MAX).contains(&v);
        if side(width) && side(height) {
            Ok(Self::Custom { width, height })
        } else {
            Err(format!(
                "a sheet of its own size is {CUSTOM_SHEET_MIN} to {CUSTOM_SHEET_MAX} mm each way"
            ))
        }
    }

    /// The name in commands (`A3`, `ANSI_B`), `custom` for a size of the
    /// user's.
    pub fn key(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A2 => "A2",
            Self::A1 => "A1",
            Self::A0 => "A0",
            Self::AnsiA => "ANSI_A",
            Self::AnsiB => "ANSI_B",
            Self::AnsiC => "ANSI_C",
            Self::AnsiD => "ANSI_D",
            Self::AnsiE => "ANSI_E",
            Self::Custom { .. } => "custom",
        }
    }

    /// The name in the title block and the lists: the named size's
    /// (`A3`, `ANSI_B`), a size of the user's as `500 x 300 mm`.
    pub fn name(self) -> String {
        match self {
            Self::Custom { width, height } => {
                format!("{} x {} mm", trim_number(width, 2), trim_number(height, 2))
            }
            named => named.key().to_owned(),
        }
    }

    pub fn is_custom(self) -> bool {
        matches!(self, Self::Custom { .. })
    }

    /// Width and height in landscape, mm: a size of the user's with its
    /// longer side first.
    pub fn landscape(self) -> (f64, f64) {
        const INCH: f64 = 25.4;
        match self {
            Self::A4 => (297.0, 210.0),
            Self::A3 => (420.0, 297.0),
            Self::A2 => (594.0, 420.0),
            Self::A1 => (841.0, 594.0),
            Self::A0 => (1189.0, 841.0),
            Self::AnsiA => (11.0 * INCH, 8.5 * INCH),
            Self::AnsiB => (17.0 * INCH, 11.0 * INCH),
            Self::AnsiC => (22.0 * INCH, 17.0 * INCH),
            Self::AnsiD => (34.0 * INCH, 22.0 * INCH),
            Self::AnsiE => (44.0 * INCH, 34.0 * INCH),
            Self::Custom { width, height } => (width.max(height), width.min(height)),
        }
    }

    /// Width and height of a sheet of this size lying so, mm: a size of
    /// the user's as it is given, whatever the orientation.
    pub fn oriented(self, orientation: Orientation) -> (f64, f64) {
        if let Self::Custom { width, height } = self {
            return (width, height);
        }
        let (long, short) = self.landscape();
        match orientation {
            Orientation::Landscape => (long, short),
            Orientation::Portrait => (short, long),
        }
    }

    /// A size from its JSON form: a name, or `{"width", "height"}` in mm.
    pub fn from_json(value: &serde_json::Value) -> Result<Self, String> {
        const WHAT: &str = "a sheet size is A4, A3, A2, A1, A0, ANSI_A to ANSI_E, or \
                            {\"width\", \"height\"} in mm";
        match value {
            serde_json::Value::String(name) => Self::ALL
                .into_iter()
                .find(|s| s.key() == name.as_str())
                .ok_or_else(|| format!("{WHAT}, not {name}")),
            serde_json::Value::Object(fields) => {
                if let Some(other) = fields.keys().find(|k| *k != "width" && *k != "height") {
                    return Err(format!("{WHAT}: it has no field {other}"));
                }
                let side = |key: &str| {
                    fields
                        .get(key)
                        .and_then(serde_json::Value::as_f64)
                        .ok_or_else(|| format!("{WHAT}: its {key} is missing"))
                };
                Self::custom(side("width")?, side("height")?)
            }
            other => Err(format!("{WHAT}, not {other}")),
        }
    }
}

impl Serialize for SheetSize {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Custom { width, height } => {
                use serde::ser::SerializeStruct;
                let mut fields = serializer.serialize_struct("SheetSize", 2)?;
                fields.serialize_field("width", &width)?;
                fields.serialize_field("height", &height)?;
                fields.end()
            }
            named => serializer.serialize_str(named.key()),
        }
    }
}

impl<'de> Deserialize<'de> for SheetSize {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(deserializer)?;
        Self::from_json(&value).map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
}

/// ISO 5456-2: third angle (the top view above the front view, the right
/// view on its right) or first angle (the top view below, the right view on
/// the left).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    #[default]
    ThirdAngle,
    FirstAngle,
}

/// The standard a drawing's dimensions are written to (mitcad#2047): ISO
/// 129-1 (values along their dimension lines, above them, reading from
/// below or from the right) or ASME Y14.5 (values horizontal, in a break
/// of the dimension line; inch values without a leading zero or the unit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standard {
    #[default]
    Iso,
    Asme,
}

impl Standard {
    /// `iso`, `asme`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Iso => "iso",
            Self::Asme => "asme",
        }
    }

    /// Whether values are written horizontal (ASME's unidirectional
    /// dimensioning).
    pub fn unidirectional(self) -> bool {
        self == Self::Asme
    }
}

/// The decimal separator a drawing writes its numbers with (mitcad#4118,
/// Drawing settings › Decimal Separator): a point (`12.5`, the default) or
/// a comma (`12,5`, as ISO drawings in much of the world want them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecimalSeparator {
    #[default]
    Point,
    Comma,
}

impl DecimalSeparator {
    /// `point`, `comma`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Point => "point",
            Self::Comma => "comma",
        }
    }

    /// A text of numbers MitCad wrote (`12.5`, `±0.05`, `.44`,
    /// `7.85 g/cm³`, `Ø6.6 ↧ 10.5`) with this separator: under Comma each
    /// point before a digit is a comma; under Point the text as it is.
    /// Never for text a person typed: that stays as typed.
    pub fn write(self, text: &str) -> String {
        match self {
            Self::Point => text.to_owned(),
            Self::Comma => {
                let mut out = String::with_capacity(text.len());
                let mut chars = text.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '.' && chars.peek().is_some_and(char::is_ascii_digit) {
                        out.push(',');
                    } else {
                        out.push(c);
                    }
                }
                out
            }
        }
    }

    /// A number text this separator wrote ([`DecimalSeparator::write`])
    /// with the digits of its leading number's whole part grouped by three
    /// (mitcad#4791): a comma under Point (`1,234.500 kg`), a point under
    /// Comma (`1.234,500 kg`), so that the group mark is never the decimal
    /// one. Below 1000 the text as it is.
    pub fn group(self, text: &str) -> String {
        let mark = match self {
            Self::Point => ',',
            Self::Comma => '.',
        };
        crate::properties::group_thousands(text, mark)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewName {
    Front,
    Top,
    Right,
    Iso,
}

impl ViewName {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Top => "top",
            Self::Right => "right",
            Self::Iso => "iso",
        }
    }

    /// The view's direction to the eye and x axis, Z up: the front from -Y,
    /// the top from +Z, the right from +X, the isometric view from the
    /// front, right and above.
    pub fn axes(self) -> (Vec3, Vec3) {
        let s3 = 1.0 / 3f64.sqrt();
        let s2 = 1.0 / 2f64.sqrt();
        match self {
            Self::Front => ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            Self::Top => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            Self::Right => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            Self::Iso => ([s3, -s3, s3], [s2, s2, 0.0]),
        }
    }
}

/// The scale: chosen to fit the sheet, or given as `"1:2"`, `"2:1"` or a
/// number (sheet millimetres per model millimetre).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ScaleChoice {
    #[default]
    Fit,
    Fixed(f64),
}

impl<'de> Deserialize<'de> for ScaleChoice {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(deserializer)?;
        let scale = match &value {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(s) if s == "fit" => return Ok(Self::Fit),
            serde_json::Value::String(s) => parse_scale(s),
            _ => None,
        };
        match scale {
            Some(s) if s.is_finite() && s > 0.0 => Ok(Self::Fixed(s)),
            _ => Err(D::Error::custom(format!(
                "a scale is \"fit\", \"1:2\", \"2:1\", an architectural scale such as 3/4\" = 1' \
                 or a positive number, not {value}"
            ))),
        }
    }
}

/// `"1:2"` as 0.5, `"2:1"` as 2; an architectural scale (mitcad#5022,
/// [`parse_architectural_scale`]) as its ratio, `3/4" = 1'` as 1/16.
pub fn parse_scale(text: &str) -> Option<f64> {
    let Some((a, b)) = text.split_once(':') else {
        return parse_architectural_scale(text).map(|(scale, _)| scale);
    };
    let a: f64 = a.trim().parse().ok()?;
    let b: f64 = b.trim().parse().ok()?;
    (a > 0.0 && b > 0.0).then_some(a / b)
}

/// The architectural scales a drawing on an inch or foot sheet offers
/// after ISO 5455's ratios (mitcad#5022), largest first, as the drawing
/// writes them.
pub const ARCHITECTURAL_SCALES: [&str; 11] = [
    "3\" = 1'-0\"",
    "1 1/2\" = 1'-0\"",
    "1\" = 1'-0\"",
    "3/4\" = 1'-0\"",
    "1/2\" = 1'-0\"",
    "3/8\" = 1'-0\"",
    "1/4\" = 1'-0\"",
    "3/16\" = 1'-0\"",
    "1/8\" = 1'-0\"",
    "3/32\" = 1'-0\"",
    "1/16\" = 1'-0\"",
];

/// An architectural scale (mitcad#5022): `a" = b'`, `a` inches on the
/// sheet for `b` feet of the model (`3/4" = 1'`, `1 1/2" = 1'-0"`,
/// `5/8" = 1'`, `1" = 10'`). `a` is a whole number, a decimal, a fraction
/// or a mixed number (`1 1/2`, `1-1/2`), `b` a positive number, an inch
/// mark of nothing after its feet allowed (`1'-0"`, `1' 0"`). Its scale,
/// `a / 12 b`, and its text as the drawing writes it, `5/8" = 1'-0"`
/// (`a` in lowest terms where it is a whole count of 1/64 inch); None for
/// anything else.
pub fn parse_architectural_scale(text: &str) -> Option<(f64, String)> {
    let (paper, model) = text.split_once('=')?;
    let paper = paper.trim().strip_suffix('"')?;
    let model = model.trim();
    let model = ["-0\"", " 0\"", "0\""]
        .into_iter()
        .find_map(|nothing| {
            model
                .strip_suffix(nothing)
                .filter(|feet| feet.trim_end().ends_with('\''))
        })
        .unwrap_or(model);
    let feet: f64 = model.trim_end().strip_suffix('\'')?.trim().parse().ok()?;
    let inches = mixed_number(paper)?;
    if !(inches.is_finite() && feet.is_finite() && inches > 0.0 && feet > 0.0) {
        return None;
    }
    let scale = inches / (12.0 * feet);
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    let steps = inches * f64::from(crate::DEFAULT_FRACTION_PRECISION);
    let paper_text = if (steps - steps.round()).abs() < 1e-9 {
        crate::fractional_length_text(
            inches * 25.4,
            crate::LengthDisplay::FractionalInches,
            crate::DEFAULT_FRACTION_PRECISION,
        )?
    } else {
        format!("{}\"", trim_number(inches, 6))
    };
    let model_text = trim_number(feet, 6);
    Some((scale, format!("{paper_text} = {model_text}'-0\"")))
}

/// A positive number written as a whole number, a decimal, a fraction or
/// a mixed number (`1 1/2`, `1-1/2`).
fn mixed_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let Some((left, denominator)) = text.split_once('/') else {
        return text.parse().ok();
    };
    let denominator: f64 = denominator.trim().parse().ok()?;
    let left = left.trim();
    let (whole, numerator) = match left.rsplit_once([' ', '-']) {
        Some((whole, numerator)) => (whole.trim().parse::<f64>().ok()?, numerator),
        None => (0.0, left),
    };
    let numerator: f64 = numerator.trim().parse().ok()?;
    (denominator > 0.0 && whole >= 0.0 && numerator >= 0.0)
        .then_some(whole + numerator / denominator)
}

/// `1:2` for 0.5, `2:1` for 2, `1:2.5` for 0.4.
pub fn scale_text(scale: f64) -> String {
    if scale >= 1.0 {
        format!("{}:1", trim_number(scale, 3))
    } else {
        format!("1:{}", trim_number(1.0 / scale, 3))
    }
}

/// The section view's plane: a Section Analysis of the document by name, or
/// a plane by a point and its normal.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum SectionChoice {
    Analysis { analysis: String },
    Plane { origin: Vec3, normal: Vec3 },
}

fn default_views() -> Vec<ViewName> {
    vec![ViewName::Front, ViewName::Top, ViewName::Right]
}

fn yes() -> bool {
    true
}

/// The choices of a drawing, as the `export_drawing` command takes them
/// (reference/drawing-views.md); the application keeps them in its settings.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingOptions {
    #[serde(default)]
    pub sheet: SheetSize,
    #[serde(default)]
    pub orientation: Orientation,
    #[serde(default)]
    pub scale: ScaleChoice,
    #[serde(default)]
    pub projection: Projection,
    #[serde(default = "default_views")]
    pub views: Vec<ViewName>,
    #[serde(default)]
    pub section: Option<SectionChoice>,
    /// Hidden edges dashed.
    #[serde(default)]
    pub hidden_lines: bool,
    /// Edges between faces that meet tangentially, thin.
    #[serde(default)]
    pub tangent_edges: bool,
    /// The overall dimensions of the views and the diameters of round holes.
    #[serde(default = "yes")]
    pub dimensions: bool,
    /// The dimensions of sketches whose plane is parallel to a view.
    #[serde(default)]
    pub sketch_dimensions: bool,
    #[serde(default = "yes")]
    pub hole_table: bool,
    /// The unit of the values (`mm`, `in`, …); the design's when left out.
    #[serde(default)]
    pub units: Option<String>,
    /// The design's name in the title block.
    #[serde(default)]
    pub title: Option<String>,
    /// The date in the title block (today's, YYYY-MM-DD, when left out).
    #[serde(default)]
    pub date: Option<String>,
    /// One sheet per body.
    #[serde(default)]
    pub per_body: bool,
    /// Exact edges (false: from a triangulation, quicker on large bodies).
    /// Bodies with free-form faces (or many B-spline edges against many
    /// faces, mitcad#1033) are drawn from a fine triangulation
    /// either way, its edges as lines and arcs where they follow them
    /// within 0.02 mm on the sheet (`ViewSpec::quick`, mitcad#962,
    /// mitcad#1671), and with them the bodies they overlap in the view.
    #[serde(default = "yes")]
    pub exact: bool,
}

impl Default for DrawingOptions {
    fn default() -> Self {
        serde_json::from_value(serde_json::json!({})).expect("the defaults")
    }
}

/// The unit the values are shown in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Units {
    pub symbol: &'static str,
    /// Millimetres per unit.
    pub mm: f64,
    /// The drawing's standard (mitcad#2047): under ASME an inch value is
    /// written without its leading zero.
    pub standard: Standard,
    /// The drawing's decimal separator (mitcad#4118): its numbers written
    /// with a point or a comma.
    pub separator: DecimalSeparator,
    /// The drawing's Length Display on an inch or foot sheet (mitcad#5022):
    /// its lengths as decimals of the unit, fractional inches (`122 1/2"`)
    /// or feet and fractional inches (`10' 2 1/2"`); decimals on every
    /// other sheet.
    pub display: crate::LengthDisplay,
    /// The drawing's Fraction Precision (mitcad#5022): the denominator its
    /// fractions are rounded to, 2 to 64.
    pub fraction: u8,
}

impl Units {
    pub const MM: Self = Self {
        symbol: "mm",
        mm: 1.0,
        standard: Standard::Iso,
        separator: DecimalSeparator::Point,
        display: crate::LengthDisplay::Decimal,
        fraction: crate::DEFAULT_FRACTION_PRECISION,
    };

    pub fn of(unit: crate::expr::LengthUnit) -> Self {
        Self {
            symbol: unit.symbol(),
            mm: unit.millimetres(),
            standard: Standard::Iso,
            separator: DecimalSeparator::Point,
            display: crate::LengthDisplay::Decimal,
            fraction: crate::DEFAULT_FRACTION_PRECISION,
        }
    }

    /// The same unit under a drawing's standard.
    pub fn under(self, standard: Standard) -> Self {
        Self { standard, ..self }
    }

    /// The same unit as a drawing writes its numbers: under its standard
    /// (mitcad#2047), with its decimal separator (mitcad#4118), and on an
    /// inch or foot sheet in its Length Display at its Fraction Precision
    /// (mitcad#5022; a metric sheet stays decimal).
    pub fn for_drawing(self, defaults: &def::DrawingDefaults) -> Self {
        Self {
            standard: defaults.standard,
            separator: defaults.decimal_separator,
            display: if self.imperial() {
                defaults.length_display
            } else {
                crate::LengthDisplay::Decimal
            },
            fraction: defaults.fraction_precision(),
            ..self
        }
    }

    /// Whether it is inches or feet, the units a drawing's Length Display
    /// applies to (mitcad#5022).
    pub fn imperial(&self) -> bool {
        self.symbol == "in" || self.symbol == "ft"
    }

    /// A number with at most `decimals` decimals, without trailing zeros,
    /// with the drawing's decimal separator (an angle's degrees, a scale).
    pub fn number(&self, value: f64, decimals: usize) -> String {
        self.separator.write(&trim_number(value, decimals))
    }

    /// Whether its values drop their leading zero (`.44`): inches under
    /// ASME (Y14.5 decimal inch dimensioning); millimetres keep theirs.
    pub fn no_leading_zero(&self) -> bool {
        self.standard == Standard::Asme && self.symbol == "in"
    }

    pub fn by_symbol(symbol: &str) -> Option<Self> {
        crate::expr::LengthUnit::ALL
            .into_iter()
            .find(|u| u.symbol() == symbol)
            .map(Self::of)
    }

    /// A length (mm) in this unit as the drawing writes it: at most two
    /// decimals in millimetres, three in larger units, without trailing
    /// zeros; with the drawing's decimal separator (mitcad#4118). In its
    /// fractional display as fractions (mitcad#5022): `1 5/8"`.
    pub fn length(&self, mm: f64) -> String {
        if let Some(text) = crate::fractional_length_text(mm, self.display, self.fraction) {
            return text;
        }
        let decimals = if self.mm < 5.0 { 2 } else { 3 };
        let text = trim_number(mm / self.mm, decimals);
        let text = if self.no_leading_zero() {
            without_leading_zero(&text)
        } else {
            text
        };
        self.separator.write(&text)
    }
}

/// A number written without the zero before its decimal point (`0.44` is
/// `.44`, `-0.005` is `-.005`, `+0.1` is `+.1`), as ASME writes inch
/// values; other numbers as they are.
pub fn without_leading_zero(text: &str) -> String {
    let (sign, rest) = match text.chars().next() {
        Some(c @ ('-' | '+' | '±')) => (&text[..c.len_utf8()], &text[c.len_utf8()..]),
        _ => ("", text),
    };
    match rest.strip_prefix("0.") {
        Some(decimals) => format!("{sign}.{decimals}"),
        None => text.to_owned(),
    }
}

/// A number with at most `decimals` decimals, without trailing zeros.
pub fn trim_number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" { "0".to_owned() } else { text }
}

// --- Small vector helpers ---------------------------------------------------

// The vector helpers live in `mitcad-vec3`; `unit` here divides by the length.
pub(crate) use mitcad_vec3::unit_div as unit;
pub(crate) use mitcad_vec3::{cross, dot};

/// The view of a section plane: the eye on its normal side, x horizontal
/// (along Z × normal) unless the plane is horizontal (then +X).
pub fn section_axes(normal: Vec3) -> (Vec3, Vec3) {
    let x = unit(cross([0.0, 0.0, 1.0], normal)).unwrap_or([1.0, 0.0, 0.0]);
    (normal, x)
}

/// Today's date as YYYY-MM-DD (UTC).
pub fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The proleptic Gregorian date of a count of days since 1970-01-01.
#[doc(hidden)]
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}
