// SPDX-License-Identifier: MIT
//! What a sheet holds: lines, arcs, polylines, filled arrowheads and texts
//! in millimetres of paper from the sheet's lower left corner, in groups
//! (a view, a dimension, a row of the hole table) that the SVG writer keeps
//! as `<g class="…">`. The writers turn the pens into line widths and
//! dashes after ISO 128 and the texts into Helvetica (ISO 3098 is a sans
//! serif: the standard fonts of PDF readers and browsers stand in for it).

use super::P2;
use super::shade::Gradient;
use super::template::ImageKind;
use mitcad_model::appearance::ImageData;
use mitcad_model::drawing::annotate_def::{AnnotationColor, TextColor};
use mitcad_model::drawing::text_style::TextStyle;

/// The widths of a drawing's three line classes, mm (mitcad#4683, Drawing
/// settings' Line Widths): narrow, wide and extra wide. The hatching's and
/// the frame's widths are not among them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineWidths {
    pub thin: f64,
    pub thick: f64,
    pub extra_thick: f64,
}

impl LineWidths {
    /// ISO 128's 0.35 series: 0.18, 0.35 and 0.7 mm, every drawing's
    /// until it chooses others.
    pub const ISO_128: Self = Self::of(mitcad_model::drawing::def::ISO_128_LINE_WIDTHS);

    const fn of(widths: [f64; 3]) -> Self {
        Self {
            thin: widths[0],
            thick: widths[1],
            extra_thick: widths[2],
        }
    }

    /// A drawing's Line Widths as its Drawing settings give them.
    pub fn of_drawing(defaults: &mitcad_model::drawing::def::DrawingDefaults) -> Self {
        Self::of(defaults.line_widths())
    }
}

impl Default for LineWidths {
    fn default() -> Self {
        Self::ISO_128
    }
}

/// The kinds of line (ISO 128-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pen {
    /// Visible edges: continuous wide.
    Thick,
    /// Lines drawn by hand to stand out: continuous extra wide, twice as
    /// wide as the wide line (mitcad#1402).
    ExtraThick,
    /// Dimension, extension and leader lines, tangent edges, a thread's
    /// roots, the title block's cells: continuous narrow.
    Thin,
    /// Hidden edges: dashed narrow.
    Hidden,
    /// Hatching of cut faces.
    Hatch,
    /// A section's cutting plane: long dash dotted narrow.
    Chain,
    /// The sheet's frame.
    Frame,
    /// Lines and arcs drawn by hand (mitcad#1447): dashed wide.
    DashedThick,
    /// Dashed extra wide.
    DashedExtraThick,
    /// Long dash dotted wide.
    ChainThick,
    /// Long dash dotted extra wide.
    ChainExtraThick,
    /// Long dash double dotted narrow (ISO 128 type 05, the phantom line,
    /// mitcad#1546): adjacent parts, other positions.
    Phantom,
    /// Long dash double dotted wide.
    PhantomThick,
    /// Long dash double dotted extra wide.
    PhantomExtraThick,
    /// Dotted narrow (ISO 128 type 07), a drawing sketch's line
    /// (mitcad#5811).
    Dotted,
    /// Dotted wide.
    DottedThick,
    /// Dotted extra wide.
    DottedExtraThick,
    /// Dash dotted narrow, short dashes (ISO 128 type 10, mitcad#5811).
    DashDot,
    /// Dash dotted wide.
    DashDotThick,
    /// Dash dotted extra wide.
    DashDotExtraThick,
}

impl Pen {
    /// Every pen, in the order of the table the drawing query gives.
    pub const ALL: [Pen; 20] = [
        Self::Thick,
        Self::ExtraThick,
        Self::Thin,
        Self::Hidden,
        Self::Hatch,
        Self::Chain,
        Self::Frame,
        Self::DashedThick,
        Self::DashedExtraThick,
        Self::ChainThick,
        Self::ChainExtraThick,
        Self::Phantom,
        Self::PhantomThick,
        Self::PhantomExtraThick,
        Self::Dotted,
        Self::DottedThick,
        Self::DottedExtraThick,
        Self::DashDot,
        Self::DashDotThick,
        Self::DashDotExtraThick,
    ];

    /// The line width, mm, by ISO 128's 0.35 series (mitcad#1112), wide
    /// lines twice as wide as narrow ones and extra wide ones twice as wide
    /// as wide ones (narrow, wide, extra wide at 1:2:4; the extra wide line
    /// mitcad#1402): [`Pen::width_in`] with [`LineWidths::ISO_128`], what
    /// a drawing without Line Widths of its own draws.
    pub fn width(self) -> f64 {
        self.width_in(&LineWidths::ISO_128)
    }

    /// The line width, mm, with a drawing's Line Widths (mitcad#4683):
    /// every pen of a width class takes its width (narrow: Thin, Hidden,
    /// Chain, Phantom; wide and extra wide with their dashed, long dash
    /// dotted and long dash double dotted forms), while the hatching's and
    /// the frame's stay. The one table of widths: the PDF, SVG and DXF
    /// writers take them from here with the sheet's [`Sheet::widths`], and
    /// the application's sheet from the drawing query (`pens`).
    pub fn width_in(self, widths: &LineWidths) -> f64 {
        match self {
            Self::Thick
            | Self::DashedThick
            | Self::ChainThick
            | Self::PhantomThick
            | Self::DottedThick
            | Self::DashDotThick => widths.thick,
            Self::ExtraThick
            | Self::DashedExtraThick
            | Self::ChainExtraThick
            | Self::PhantomExtraThick
            | Self::DottedExtraThick
            | Self::DashDotExtraThick => widths.extra_thick,
            // ISO 128 draws hidden outlines with the narrow line.
            Self::Thin
            | Self::Chain
            | Self::Hidden
            | Self::Phantom
            | Self::Dotted
            | Self::DashDot => widths.thin,
            Self::Hatch => 0.13,
            Self::Frame => 0.5,
        }
    }

    /// Its name in the drawing query's items.
    pub fn name(self) -> &'static str {
        match self {
            Self::Thick => "thick",
            Self::ExtraThick => "extra_thick",
            Self::Thin => "thin",
            Self::Hidden => "hidden",
            Self::Hatch => "hatch",
            Self::Chain => "chain",
            Self::Frame => "frame",
            Self::DashedThick => "dashed_thick",
            Self::DashedExtraThick => "dashed_extra_thick",
            Self::ChainThick => "chain_thick",
            Self::ChainExtraThick => "chain_extra_thick",
            Self::Phantom => "phantom",
            Self::PhantomThick => "phantom_thick",
            Self::PhantomExtraThick => "phantom_extra_thick",
            Self::Dotted => "dotted",
            Self::DottedThick => "dotted_thick",
            Self::DottedExtraThick => "dotted_extra_thick",
            Self::DashDot => "dash_dot",
            Self::DashDotThick => "dash_dot_thick",
            Self::DashDotExtraThick => "dash_dot_extra_thick",
        }
    }

    /// Its dashes and gaps `scale` times as long, mm (mitcad#6007: a title
    /// block line's Pattern Scale); empty for a continuous line.
    pub fn dashes_scaled(self, scale: f64) -> Vec<f64> {
        self.dashes().iter().map(|d| d * scale).collect()
    }

    /// Dash and gap lengths, mm; empty for a continuous line. A pattern
    /// has the same dashes at every width (mitcad#1447).
    pub fn dashes(self) -> &'static [f64] {
        match self {
            Self::Hidden | Self::DashedThick | Self::DashedExtraThick => &[3.0, 1.0],
            Self::Chain | Self::ChainThick | Self::ChainExtraThick => &[12.0, 1.5, 0.5, 1.5],
            Self::Phantom | Self::PhantomThick | Self::PhantomExtraThick => {
                &[12.0, 1.5, 0.5, 1.5, 0.5, 1.5]
            }
            // Dots as short as the narrow line is wide, three times that
            // apart (mitcad#5811).
            Self::Dotted | Self::DottedThick | Self::DottedExtraThick => &[0.5, 1.5],
            Self::DashDot | Self::DashDotThick | Self::DashDotExtraThick => &[3.0, 1.0, 0.5, 1.0],
            Self::Thick | Self::ExtraThick | Self::Thin | Self::Hatch | Self::Frame => &[],
        }
    }

    /// The name of its line type in a DXF file (mitcad#1546): `CONTINUOUS`,
    /// `DASHED`, `CHAIN` (long dash dotted) or `PHANTOM` (long dash double
    /// dotted), each defined by [`Pen::dashes`].
    pub fn line_type(self) -> &'static str {
        match self {
            Self::Hidden | Self::DashedThick | Self::DashedExtraThick => "DASHED",
            Self::Chain | Self::ChainThick | Self::ChainExtraThick => "CHAIN",
            Self::Phantom | Self::PhantomThick | Self::PhantomExtraThick => "PHANTOM",
            Self::Dotted | Self::DottedThick | Self::DottedExtraThick => "DOT",
            Self::DashDot | Self::DashDotThick | Self::DashDotExtraThick => "DASHDOT",
            Self::Thick | Self::ExtraThick | Self::Thin | Self::Hatch | Self::Frame => "CONTINUOUS",
        }
    }

    /// The layer of a DXF file. The pens of lines and arcs drawn by hand
    /// wider than narrow and not continuous (mitcad#1447) have their own:
    /// the narrow pattern's layer with the width (`HIDDEN_THICK`).
    pub fn layer(self) -> &'static str {
        match self {
            Self::Thick => "VISIBLE",
            Self::ExtraThick => "EXTRA_THICK",
            Self::Thin => "THIN",
            Self::Hidden => "HIDDEN",
            Self::Hatch => "HATCH",
            Self::Chain => "SECTION_LINE",
            Self::Frame => "FRAME",
            Self::DashedThick => "HIDDEN_THICK",
            Self::DashedExtraThick => "HIDDEN_EXTRA_THICK",
            Self::ChainThick => "SECTION_LINE_THICK",
            Self::ChainExtraThick => "SECTION_LINE_EXTRA_THICK",
            Self::Phantom => "PHANTOM",
            Self::PhantomThick => "PHANTOM_THICK",
            Self::PhantomExtraThick => "PHANTOM_EXTRA_THICK",
            Self::Dotted => "DOTTED",
            Self::DottedThick => "DOTTED_THICK",
            Self::DottedExtraThick => "DOTTED_EXTRA_THICK",
            Self::DashDot => "DASH_DOT",
            Self::DashDotThick => "DASH_DOT_THICK",
            Self::DashDotExtraThick => "DASH_DOT_EXTRA_THICK",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// A text's letters (mitcad#5247): regular, bold, italic or both, as the
/// DXF writer takes them too. Bold letters are wider ([`text_width_in`]);
/// the PDF and SVG writers take Helvetica's bold and oblique faces for
/// them. Every text but a table's styled header and a styled text, note,
/// title block field or custom table cell (mitcad#5430) is regular.
pub use mitcad_dxf::TextFace;

/// A text style's face (mitcad#5430): its Bold and Italic; its Underline
/// is a line of its own ([`Group::text_in_style`]).
pub fn face_of(style: TextStyle) -> TextFace {
    TextFace {
        bold: style.bold,
        italic: style.italic,
    }
}

/// How far under its baseline an underline runs, per height of capitals
/// (mitcad#5430): Helvetica's underline position, 100 / 1000 em.
pub const UNDERLINE_DROP: f64 = 0.1 / CAP_HEIGHT;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Line {
        pen: Pen,
        a: P2,
        b: P2,
    },
    /// Counter-clockwise from `start` to `end`, radians.
    Arc {
        pen: Pen,
        center: P2,
        radius: f64,
        start: f64,
        end: f64,
    },
    Polyline {
        pen: Pen,
        points: Vec<P2>,
        closed: bool,
    },
    /// A filled polygon (an arrowhead).
    Fill {
        points: Vec<P2>,
    },
    /// A polygon filled with a linear gradient without an outline: a
    /// shaded view's face (mitcad#707), its body's colour lit across it
    /// (mitcad#2660, [`super::shade`]).
    Shade {
        points: Vec<P2>,
        paint: Gradient,
    },
    /// `height` is the height of capitals (ISO 3098's h), `angle` the
    /// baseline's direction (radians), `at` the anchor on the baseline,
    /// `face` its letters (mitcad#5247: regular but for a table's styled
    /// headers).
    Text {
        at: P2,
        height: f64,
        angle: f64,
        anchor: Anchor,
        text: String,
        face: TextFace,
    },
    /// An image (a title block's logo, mitcad#1625) stretched over its box:
    /// `at` its lower left corner, `size` its width and height, the box
    /// already of the image's proportions (`template::fitted_box`). `data`
    /// is the file's bytes as base64.
    Image {
        at: P2,
        size: P2,
        kind: ImageKind,
        data: ImageData,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// `view`, `dimension`, `callout`, `hole-tag`, `hole-table`,
    /// `hole-row`, `section-line`, `title-block` or `frame`.
    pub class: &'static str,
    pub id: Option<String>,
    pub items: Vec<Item>,
    /// An annotation's own color (mitcad#3188): its lines, arrows and fills
    /// in it on the sheet, in the PDF and the SVG, on layers of their own in
    /// the DXF and the DWG ([`super::dxf`]). None: the sheet's ink.
    pub color: Option<AnnotationColor>,
    /// The ink of its texts (mitcad#5680): its annotation's text color
    /// worked out ([`TextColor::ink`]), the same as `color` unless the
    /// annotation gives its texts a color of their own. None: the sheet's
    /// ink.
    pub text_color: Option<AnnotationColor>,
    /// Its lines whose dashes and gaps are drawn longer or shorter than
    /// their pen's (mitcad#6007: a title block line's Pattern Scale): the
    /// item's index in `items` and the factor, in the order of the items.
    /// Every other line's dashes are its pen's ([`Group::dash_scale`]).
    pub dash_scales: Vec<(usize, f64)>,
    /// Drawn faded on the screen (mitcad#6137): a sheet's own line, arc,
    /// text or hatch on a locked layer, or beside a block or an external
    /// reference edited in place on the sheet. The writers of files do not
    /// look at it: plots and exports draw it as it is.
    pub faded: bool,
    /// Where the group is filled in by hand (mitcad#6963: an inspection
    /// table's blank cells and its final sign-off row), as form fields:
    /// the PDF writer makes a field of each. No other writer, and not the
    /// screen, looks at them.
    pub fields: Vec<FormField>,
}

/// A place on a sheet filled in by hand, or in the PDF's form
/// (mitcad#6963).
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    /// Its name in the form and its tooltip, in words (`Item 3 Inspected
    /// Value`).
    pub name: String,
    pub kind: FieldKind,
    /// Its lower left and upper right corner on the sheet, mm.
    pub min: P2,
    pub max: P2,
    /// Its letters' height of capitals, mm.
    pub height: f64,
}

/// What a form field takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// A text typed in it.
    Text,
    /// A digital signature.
    Signature,
}

impl Group {
    pub fn new(class: &'static str) -> Self {
        Self {
            class,
            id: None,
            items: Vec::new(),
            color: None,
            text_color: None,
            dash_scales: Vec::new(),
            faded: false,
            fields: Vec::new(),
        }
    }

    /// The factor of item `index`'s dashes and gaps (mitcad#6007): 1 but
    /// for a line drawn with [`Group::scaled_line`].
    pub fn dash_scale(&self, index: usize) -> f64 {
        self.dash_scales
            .iter()
            .find(|(at, _)| *at == index)
            .map_or(1.0, |(_, scale)| *scale)
    }

    /// A line whose pen's dashes and gaps are `scale` times as long
    /// (mitcad#6007); a continuous pen's or a scale of 1 draws as
    /// [`Group::line`].
    pub fn scaled_line(&mut self, pen: Pen, a: P2, b: P2, scale: f64) {
        if scale != 1.0 && scale.is_finite() && scale > 0.0 && !pen.dashes().is_empty() {
            self.dash_scales.push((self.items.len(), scale));
        }
        self.line(pen, a, b);
    }

    /// Its annotation's colors (mitcad#3188, mitcad#5680): `color` for its
    /// lines, arrows and fills; `text` for its texts, None (Same as Color)
    /// for `color`.
    pub fn paint(&mut self, color: Option<AnnotationColor>, text: Option<TextColor>) {
        self.color = color;
        self.text_color = TextColor::ink(text, color);
    }

    pub fn line(&mut self, pen: Pen, a: P2, b: P2) {
        self.items.push(Item::Line { pen, a, b });
    }

    pub fn text(
        &mut self,
        at: P2,
        height: f64,
        angle: f64,
        anchor: Anchor,
        text: impl Into<String>,
    ) {
        self.styled_text(at, height, angle, anchor, text, TextFace::default());
    }

    /// A text in its own face (mitcad#5247).
    pub fn styled_text(
        &mut self,
        at: P2,
        height: f64,
        angle: f64,
        anchor: Anchor,
        text: impl Into<String>,
        face: TextFace,
    ) {
        self.items.push(Item::Text {
            at,
            height,
            angle,
            anchor,
            text: text.into(),
            face,
        });
    }

    /// A text in a style (mitcad#5430): Bold and Italic its face, and with
    /// Underline a thin line under it, as long as the text is wide in its
    /// face, [`UNDERLINE_DROP`] of its height under its baseline. A Normal
    /// style writes what [`Group::text`] writes.
    pub fn text_in_style(
        &mut self,
        at: P2,
        height: f64,
        angle: f64,
        anchor: Anchor,
        text: impl Into<String>,
        style: TextStyle,
    ) {
        let text = text.into();
        let face = face_of(style);
        if style.underline && !text.trim().is_empty() {
            let width = text_width_in(&text, height, face);
            let start = match anchor {
                Anchor::Start => 0.0,
                Anchor::Middle => -width / 2.0,
                Anchor::End => -width,
            };
            let (c, s) = (angle.cos(), angle.sin());
            let drop = UNDERLINE_DROP * height;
            // Down from the baseline, square to it.
            let base = [at[0] + drop * s, at[1] - drop * c];
            let a = [base[0] + start * c, base[1] + start * s];
            let b = [a[0] + width * c, a[1] + width * s];
            self.line(Pen::Thin, a, b);
        }
        self.styled_text(at, height, angle, anchor, text, face);
    }

    /// Every text item from `from` on given a style (mitcad#5430): its
    /// face, and with Underline a line under each, as
    /// [`Group::text_in_style`] draws them. What a layout wrote with
    /// [`Group::text`] (a note's lines beside its leader) so takes its
    /// annotation's style.
    pub fn style_texts(&mut self, from: usize, style: TextStyle) {
        if style.is_normal() {
            return;
        }
        let from = from.min(self.items.len());
        let laid: Vec<Item> = self.items.split_off(from);
        // A scaled line's factor follows it to its new place (mitcad#6007).
        let mut moved = Vec::new();
        self.dash_scales.retain(|&(at, scale)| {
            if at >= from {
                moved.push((at, scale));
            }
            at < from
        });
        for (offset, item) in laid.into_iter().enumerate() {
            if let Some((_, scale)) = moved.iter().find(|(at, _)| *at == from + offset) {
                self.dash_scales.push((self.items.len(), *scale));
            }
            match item {
                Item::Text {
                    at,
                    height,
                    angle,
                    anchor,
                    text,
                    ..
                } => self.text_in_style(at, height, angle, anchor, text, style),
                other => self.items.push(other),
            }
        }
    }

    pub fn rect(&mut self, pen: Pen, min: P2, max: P2) {
        self.items.push(Item::Polyline {
            pen,
            points: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
            closed: true,
        });
    }
}

/// One sheet of a drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// mm.
    pub width: f64,
    pub height: f64,
    pub title: String,
    pub groups: Vec<Group>,
    /// Its drawing's Line Widths (mitcad#4683): the widths its pens are
    /// written with ([`Pen::width_in`]).
    pub widths: LineWidths,
}

impl Sheet {
    pub fn groups_of<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a Group> + 'a {
        self.groups.iter().filter(move |g| g.class == class)
    }
}

/// Helvetica's cap height and widths: the sheets' font, whose metrics the
/// 2D drafting texts are laid out with too (mitcad#4744), kept with them in
/// `mitcad-drafting`'s `text::fonts`.
pub use mitcad_model::drafting::text::fonts::{CAP_HEIGHT, font_size, is_wide, text_width};

/// Helvetica-Bold's advance widths (per 1000 em) of the printable ASCII
/// characters from the space on (mitcad#5247: a bold header is wider).
const BOLD_WIDTHS: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278,
    278, // ' '..'/'
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // '0'..'9'
    333, 333, 584, 584, 584, 611, 975, // ':'..'@'
    722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, // 'A'..'M'
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, // 'N'..'Z'
    333, 278, 333, 584, 556, 333, // '['..'`'
    556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, // 'a'..'m'
    611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, // 'n'..'z'
    389, 280, 389, 584, // '{'..'~'
];

/// The advance width of a bold character, per 1000 em (Helvetica-Bold's;
/// a full-width character stays one em).
fn bold_char_width(c: char) -> u16 {
    match c {
        ' '..='~' => BOLD_WIDTHS[c as usize - 32],
        'Ø' => 778,
        'ø' => 611,
        '°' => 400,
        '±' | '×' => 584,
        c if is_wide(c) => 1000,
        _ => 611,
    }
}

/// How wide a text is in the drawing's font in this face, mm
/// (mitcad#5247): bold letters are wider; an oblique letter is as wide as
/// its upright one.
pub fn text_width_in(text: &str, height: f64, face: TextFace) -> f64 {
    if !face.bold {
        return text_width(text, height);
    }
    let em: f64 = text
        .chars()
        .map(|c| f64::from(bold_char_width(c)))
        .sum::<f64>()
        / 1000.0;
    em * font_size(height)
}
