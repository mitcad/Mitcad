// SPDX-License-Identifier: MIT
//! A multiline text as the in-place editor shows it and gives it back
//! (mitcad#5222, the query `drafting_mtext_format`): its paragraphs with
//! their properties (alignment, indents, tab stops, spacing, a column
//! break before them) and their spans with their formats (font, bold,
//! italic, height, width factor, slant, tracking, color, lines, a stack),
//! so that the editor shows the text as it is drawn and not as its codes;
//! and the codes again from such paragraphs.
//!
//! A span's text is given as its letters: a tab as a tab (`^I` in the
//! codes), a special as its character. Only a backslash and the braces
//! keep their codes (`\\`, `\{`, `\}`), because what is typed into a span
//! is written back as it is: codes typed in the editor stay codes, as
//! they are typed on the command line.

use serde::{Deserialize, Serialize};

use super::codes::{
    Format, Paragraph, ParagraphAlign, ParagraphProps, Span, Stack, StackKind, TabKind, TabStop,
    parse_mtext,
};
use crate::entity::Color;
use crate::text::frame::SpacingStyle;

fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// A stack as the editor has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichStack {
    pub top: String,
    pub bottom: String,
    /// `bar` (`/`), `diagonal` (`#`) or `tolerance` (`^`).
    pub kind: String,
}

/// A span as the editor has it: its letters and what its codes set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RichSpan {
    pub text: String,
    /// `\f`: a font of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    /// `\H…x`: its capitals' height over the text's.
    #[serde(skip_serializing_if = "is_one")]
    pub height: f64,
    /// `\H…`: its capitals' height of its own, in the drawing's unit
    /// (instead of `height`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub absolute_height: Option<f64>,
    /// `\W`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_factor: Option<f64>,
    /// `\Q`, radians.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oblique: Option<f64>,
    /// `\T`.
    #[serde(skip_serializing_if = "is_one")]
    pub tracking: f64,
    /// `\C` or `\c`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// `#rrggbb` its color shows as (an index color's), for the editor;
    /// not read back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rgb: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub overline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    /// `\A`: 0 bottom, 1 middle, 2 top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valign: Option<u8>,
    /// `\S`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<RichStack>,
}

impl Default for RichSpan {
    fn default() -> RichSpan {
        RichSpan {
            text: String::new(),
            font: None,
            bold: false,
            italic: false,
            height: one(),
            absolute_height: None,
            width_factor: None,
            oblique: None,
            tracking: one(),
            color: None,
            rgb: None,
            underline: false,
            overline: false,
            strike: false,
            valign: None,
            stack: None,
        }
    }
}

/// A tab stop as the editor has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RichTab {
    /// In heights of the text, from the column's left side.
    pub at: f64,
    /// `left`, `center`, `right` or `decimal`.
    #[serde(default = "left")]
    pub kind: String,
}

fn left() -> String {
    "left".to_string()
}

/// A paragraph's own line spacing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RichSpacing {
    pub style: SpacingStyle,
    pub factor: f64,
}

/// A paragraph as the editor has it: lengths in heights of the text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RichParagraph {
    pub spans: Vec<RichSpan>,
    /// `left`, `center` or `right`; none for the attachment's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    /// The first line's indent from the left one.
    #[serde(skip_serializing_if = "is_zero")]
    pub first: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub left: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub right: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<RichTab>,
    #[serde(skip_serializing_if = "is_zero")]
    pub before: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub after: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spacing: Option<RichSpacing>,
    /// It starts the next column (`\N`).
    #[serde(skip_serializing_if = "is_false")]
    pub column_break: bool,
}

fn stack_kind_name(kind: StackKind) -> &'static str {
    match kind {
        StackKind::Bar => "bar",
        StackKind::Diagonal => "diagonal",
        StackKind::Tolerance => "tolerance",
    }
}

fn stack_kind_of(name: &str) -> StackKind {
    match name {
        "diagonal" => StackKind::Diagonal,
        "tolerance" => StackKind::Tolerance,
        _ => StackKind::Bar,
    }
}

fn tab_kind_name(kind: TabKind) -> &'static str {
    match kind {
        TabKind::Left => "left",
        TabKind::Center => "center",
        TabKind::Right => "right",
        TabKind::Decimal => "decimal",
    }
}

fn tab_kind_of(name: &str) -> TabKind {
    match name {
        "center" => TabKind::Center,
        "right" => TabKind::Right,
        "decimal" => TabKind::Decimal,
        _ => TabKind::Left,
    }
}

fn align_name(align: ParagraphAlign) -> &'static str {
    match align {
        ParagraphAlign::Left => "left",
        ParagraphAlign::Center => "center",
        ParagraphAlign::Right => "right",
    }
}

/// A color's `#rrggbb` as it shows; none by layer and by block.
fn rgb_of(color: Color) -> Option<String> {
    let [r, g, b] = match color {
        Color::Index(i) => mitcad_dwg::objects::aci_rgb(i),
        Color::Rgb(rgb) => rgb,
        Color::ByLayer | Color::ByBlock => return None,
    };
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// A span's letters with a backslash and the braces in their codes.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '{' | '}') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn rich_span(span: &Span) -> RichSpan {
    let f = &span.format;
    let (height, absolute_height) = if f.height < 0.0 {
        (1.0, Some(-f.height))
    } else {
        (f.height, None)
    };
    RichSpan {
        // A stack as its code's parts and separator, which the editor
        // reads back.
        text: match &span.stack {
            Some(stack) => stack.code(),
            None => escaped(&span.text),
        },
        font: f.font.clone(),
        bold: f.bold,
        italic: f.italic,
        height,
        absolute_height,
        width_factor: f.width_factor,
        oblique: f.oblique,
        tracking: f.tracking,
        color: f.color,
        rgb: f.color.and_then(rgb_of),
        underline: f.underline,
        overline: f.overline,
        strike: f.strike,
        valign: f.valign,
        stack: span.stack.as_ref().map(|s| RichStack {
            top: s.top.clone(),
            bottom: s.bottom.clone(),
            kind: stack_kind_name(s.kind).to_string(),
        }),
    }
}

fn rich_paragraph(p: &Paragraph) -> RichParagraph {
    let props = &p.props;
    RichParagraph {
        spans: p.spans.iter().map(rich_span).collect(),
        align: p.align.map(|a| align_name(a).to_string()),
        first: props.first,
        left: props.left,
        right: props.right,
        tabs: props
            .tabs
            .iter()
            .map(|t| RichTab {
                at: t.at,
                kind: tab_kind_name(t.kind).to_string(),
            })
            .collect(),
        before: props.before,
        after: props.after,
        spacing: props
            .spacing
            .map(|(style, factor)| RichSpacing { style, factor }),
        column_break: p.column_break,
    }
}

/// A multiline text's codes as the editor's paragraphs.
pub fn to_rich(text: &str) -> Vec<RichParagraph> {
    parse_mtext(text).iter().map(rich_paragraph).collect()
}

/// A number as the codes write it: to ten decimals, without trailing
/// zeros.
pub(crate) fn num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let text = format!("{v:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "" | "-0" => "0".to_string(),
        t => t.to_string(),
    }
}

/// A span's codes over the text's own format (none for its own).
fn span_codes(span: &RichSpan) -> String {
    let mut codes = String::new();
    if span.font.is_some() || span.bold || span.italic {
        codes.push_str(&format!(
            "\\f{}|b{}|i{};",
            span.font.as_deref().unwrap_or(""),
            u8::from(span.bold),
            u8::from(span.italic)
        ));
    }
    if let Some(h) = span.absolute_height.filter(|h| h.is_finite() && *h > 0.0) {
        codes.push_str(&format!("\\H{};", num(h)));
    } else if span.height.is_finite() && span.height > 0.0 && span.height != 1.0 {
        codes.push_str(&format!("\\H{}x;", num(span.height)));
    }
    if let Some(w) = span.width_factor.filter(|w| w.is_finite() && *w > 0.0) {
        codes.push_str(&format!("\\W{};", num(w)));
    }
    if let Some(a) = span.oblique.filter(|a| a.is_finite()) {
        codes.push_str(&format!("\\Q{};", num(a.to_degrees())));
    }
    if span.tracking.is_finite() && span.tracking > 0.0 && span.tracking != 1.0 {
        codes.push_str(&format!("\\T{};", num(span.tracking)));
    }
    match span.color {
        Some(Color::ByLayer) => codes.push_str("\\C256;"),
        Some(Color::ByBlock) => codes.push_str("\\C0;"),
        Some(Color::Index(i)) => codes.push_str(&format!("\\C{i};")),
        Some(Color::Rgb([r, g, b])) => {
            let n = u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16);
            codes.push_str(&format!("\\c{n};"));
        }
        None => {}
    }
    if let Some(a) = span.valign.filter(|a| *a <= 2) {
        codes.push_str(&format!("\\A{a};"));
    }
    for (on, code) in [
        (span.underline, "\\L"),
        (span.overline, "\\O"),
        (span.strike, "\\K"),
    ] {
        if on {
            codes.push_str(code);
        }
    }
    codes
}

/// A span's letters as the codes write them: a tab as `^I`, a new line
/// as a new paragraph; the rest as typed.
fn span_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\t', "^I")
        .replace('\n', "\\P")
}

/// A paragraph's properties as a `\p` code; none when it has none.
fn paragraph_code(p: &RichParagraph) -> Option<String> {
    let mut fields: Vec<String> = Vec::new();
    for (letter, v) in [('i', p.first), ('l', p.left), ('r', p.right)] {
        if v.is_finite() && v != 0.0 {
            fields.push(format!("{letter}{}", num(v)));
        }
    }
    for (letter, v) in [('b', p.before), ('a', p.after)] {
        if v.is_finite() && v > 0.0 {
            fields.push(format!("{letter}{}", num(v)));
        }
    }
    if let Some(s) = p.spacing.filter(|s| s.factor.is_finite() && s.factor > 0.0) {
        let style = match s.style {
            SpacingStyle::AtLeast => 'a',
            SpacingStyle::Exactly => 'e',
        };
        fields.push(format!("s{style}{}", num(s.factor)));
    }
    if let Some(align) = p.align.as_deref() {
        let letter = match align {
            "center" => 'c',
            "right" => 'r',
            _ => 'l',
        };
        fields.push(format!("q{letter}"));
    }
    let stops: Vec<String> = p
        .tabs
        .iter()
        .filter(|t| t.at.is_finite() && t.at >= 0.0)
        .map(|t| {
            let kind = match tab_kind_of(&t.kind) {
                TabKind::Left => "",
                TabKind::Center => "c",
                TabKind::Right => "r",
                TabKind::Decimal => "d",
            };
            format!("{kind}{}", num(t.at))
        })
        .collect();
    if !stops.is_empty() {
        fields.push(format!("t{}", stops.join(",")));
    }
    (!fields.is_empty()).then(|| format!("\\px{};", fields.join(",")))
}

/// The editor's paragraphs as a multiline text's codes: each paragraph
/// after a `\P` (`\N` when it starts the next column), its properties in
/// braces of its own (so that the next paragraph has its own), each span
/// in a format of its own in braces.
pub fn from_rich(paragraphs: &[RichParagraph]) -> String {
    let mut out = String::new();
    for (i, p) in paragraphs.iter().enumerate() {
        if i > 0 {
            out.push_str(if p.column_break { "\\N" } else { "\\P" });
        }
        let code = paragraph_code(p);
        if let Some(code) = &code {
            out.push('{');
            out.push_str(code);
        }
        for span in &p.spans {
            let codes = span_codes(span);
            let body = match &span.stack {
                Some(s) => {
                    let kind = stack_kind_of(&s.kind);
                    format!("\\S{}{}{};", s.top, kind.separator(), s.bottom)
                }
                None if span.text.is_empty() => continue,
                None => span_text(&span.text),
            };
            if codes.is_empty() {
                out.push_str(&body);
            } else {
                out.push('{');
                out.push_str(&codes);
                out.push_str(&body);
                out.push('}');
            }
        }
        if code.is_some() {
            out.push('}');
        }
    }
    out
}

/// A stack of the editor's as the codes' (for tests and the layout).
pub fn stack_of(s: &RichStack) -> Stack {
    Stack {
        top: s.top.clone(),
        bottom: s.bottom.clone(),
        kind: stack_kind_of(&s.kind),
    }
}

/// A paragraph's properties of the editor's as the codes'.
pub fn props_of(p: &RichParagraph) -> ParagraphProps {
    ParagraphProps {
        first: p.first,
        left: p.left,
        right: p.right,
        tabs: p
            .tabs
            .iter()
            .map(|t| TabStop {
                at: t.at,
                kind: tab_kind_of(&t.kind),
            })
            .collect(),
        before: p.before,
        after: p.after,
        spacing: p.spacing.map(|s| (s.style, s.factor)),
    }
}

/// A span's format of the editor's as the codes'.
pub fn format_of(span: &RichSpan) -> Format {
    Format {
        font: span.font.clone(),
        bold: span.bold,
        italic: span.italic,
        height: span.absolute_height.map_or(span.height, |h| -h),
        width_factor: span.width_factor,
        oblique: span.oblique,
        tracking: span.tracking,
        color: span.color,
        underline: span.underline,
        overline: span.overline,
        strike: span.strike,
        valign: span.valign,
    }
}
