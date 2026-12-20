// SPDX-License-Identifier: MIT
//! Text and Multiline Text (mitcad#4744).
//!
//! - **Text** (`TEXT`, alias `DT`): a start point (or the point its
//!   justification names), the height (unless the style has a fixed one),
//!   the rotation angle, then lines of text, each a `TEXT` of its own a
//!   line pitch under the one before, until Enter on an empty line. Its
//!   options at the first point: Justify and Style.
//! - **Multiline Text** (`MTEXT`, alias `T`): two corners of the box its
//!   lines wrap in, then its text: each line typed (or each line of the
//!   view's text editor) a paragraph, until Enter on an empty line. Its
//!   options at the corners (mitcad#5222): Height, Justify (the
//!   attachment, top left to bottom right), Line spacing (at least or
//!   exactly, and its factor), Rotation, Style, Width (instead of the
//!   opposite corner) and Columns (dynamic, static with their number, or
//!   none; their gutter and height).
//!
//! Both write in the current text style ([`crate::text::style`]); a
//! style's fixed height is every new text's.

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{EntityKind, MText};
use crate::handle::Handle;
use crate::header::Measurement;
use crate::space::{Drafting, SpaceId};
use crate::text::codes::typed_to_mtext;
use crate::text::frame::{ColumnKind, Columns, SpacingStyle};
use crate::text::layout::LINE_PITCH;
use crate::text::style::TextStyleUse;

/// A new text's height when neither its style nor the drawing gives one:
/// 2.5 mm, or 0.2 in in an imperial drawing, in the space's unit.
pub(super) fn default_height(drafting: &Drafting, space: &SpaceId) -> f64 {
    let style = drafting.tables.current_text_style_use();
    if style.height > 0.0 {
        return style.height;
    }
    if let SpaceId::Model = space
        && let Some(v) = drafting.header.other("$TEXTSIZE")
        && let Some(h) = v
            .groups
            .iter()
            .find(|g| g.0 == 40)
            .and_then(|g| g.1.trim().parse::<f64>().ok())
            .filter(|h| h.is_finite() && *h > 0.0)
    {
        return h;
    }
    let mm = match drafting.header.measurement {
        Measurement::Metric => 2.5,
        Measurement::Imperial => 5.08,
    };
    mm / drafting.mm_per_unit(space).max(1e-12)
}

/// The style a command writes with: the one it was given, else the
/// current one.
pub(super) fn style_use(drafting: &Drafting, style: Option<Handle>) -> TextStyleUse {
    match style {
        Some(h) => drafting.tables.text_style_for(h),
        None => drafting.tables.current_text_style_use(),
    }
}

/// A text style typed by name: its entry, or why not.
pub(super) fn style_typed(drafting: &Drafting, value: &Value) -> Result<Option<Handle>, String> {
    match value {
        Value::Text(name) => match drafting.tables.text_style_named(name.trim()) {
            Some(h) => Ok(Some(h)),
            None => Err(format!("The drawing has no text style “{}”.", name.trim())),
        },
        Value::Enter => Ok(None),
        _ => Err("Type a text style's name.".to_string()),
    }
}

/// The request for a text style's name, the current one by default.
pub(super) fn style_request(drafting: &Drafting, style: Option<Handle>) -> Request {
    let current = style_use(drafting, style);
    Request::new(Ask::Text, "Text style name").default(Value::Text(current.name))
}

/// Adds an entity drawn by a text command to the space.
pub(super) fn add_to_space(cx: &mut Context<'_>, kind: EntityKind) -> Result<Handle, String> {
    let common = cx.drafting.new_common();
    cx.drafting
        .add(cx.space, common, kind)
        .ok_or_else(|| "The drawing has no such space.".to_string())
}

/// A single-line text's justification, as Text asks it.
const JUSTIFY: [(&str, &str, u8); 6] = [
    ("left", "Left", 0),
    ("center", "Center", 1),
    ("right", "Right", 2),
    ("middle", "Middle", 4),
    ("align", "Align", 3),
    ("fit", "Fit", 5),
];

/// What Text asks besides its points and values.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Pending {
    #[default]
    Nothing,
    Style,
    Justify,
}

/// The command `text`.
#[derive(Default)]
pub struct TextCommand {
    pending: Pending,
    style: Option<Handle>,
    /// DXF 72: 0 left, 1 center, 2 right, 3 aligned, 4 middle, 5 fit.
    justify: u8,
    start: Option<P2>,
    end: Option<P2>,
    height: Option<f64>,
    rotation: Option<f64>,
    /// How many lines it has written.
    lines: usize,
}

/// A new run of Text.
pub fn make_text() -> Box<dyn Command> {
    Box::<TextCommand>::default()
}

impl TextCommand {
    /// Aligned and fit texts lie between two points.
    fn two_points(&self) -> bool {
        matches!(self.justify, 3 | 5)
    }

    fn start_prompt(&self) -> &'static str {
        match self.justify {
            1 => "Center point of the baseline",
            2 => "Right end of the baseline",
            4 => "Middle point",
            3 | 5 => "First end of the baseline",
            _ => "Start point",
        }
    }

    /// Writes a line of text below the ones before.
    fn write(&mut self, typed: &str, cx: &mut Context<'_>) -> Result<(), String> {
        let (Some(start), Some(height)) = (self.start, self.height) else {
            return Err("Give the text's point first.".to_string());
        };
        let style = style_use(cx.drafting, self.style);
        let rotation = match (self.two_points(), self.end) {
            (true, Some(end)) => (end[1] - start[1]).atan2(end[0] - start[0]),
            _ => self.rotation.unwrap_or(0.0),
        };
        // Each line a pitch under the one before, across the baseline.
        let step = height * LINE_PITCH * self.lines as f64;
        let down = [rotation.sin() * step, -rotation.cos() * step];
        let shift = |p: P2| [p[0] + down[0], p[1] + down[1]];
        let mut text = style.text(shift(start), height, rotation, typed);
        text.halign = self.justify;
        text.align_at = match (self.justify, self.end) {
            (0, _) => None,
            (3 | 5, Some(end)) => Some(shift(end)),
            _ => Some(shift(start)),
        };
        add_to_space(cx, EntityKind::Text(text))?;
        self.lines += 1;
        Ok(())
    }
}

impl Command for TextCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        match self.pending {
            Pending::Style => return style_request(drafting, self.style),
            Pending::Justify => {
                let mut r = Request::new(Ask::Choice, "Justification");
                for (id, name, _) in JUSTIFY {
                    r = r.option(id, name);
                }
                return r;
            }
            Pending::Nothing => {}
        }
        let Some(start) = self.start else {
            return Request::new(Ask::Point, self.start_prompt())
                .option("justify", "Justify")
                .option("style", "Style");
        };
        if self.two_points() && self.end.is_none() {
            return Request::new(Ask::Point, "Second end of the baseline").base(Some(start));
        }
        let fixed = style_use(drafting, self.style).height > 0.0;
        if self.height.is_none() && !fixed && self.justify != 3 {
            let h = default_height(drafting, space);
            return Request::new(Ask::Distance, "Height")
                .default(Value::Distance(h))
                .base(Some(start));
        }
        if self.rotation.is_none() && !self.two_points() {
            return Request::new(Ask::Angle, "Rotation angle")
                .default(Value::Angle(0.0))
                .base(Some(start));
        }
        let prompt = if self.lines == 0 { "Text" } else { "Next line" };
        Request::new(Ask::Text, prompt)
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match self.pending {
            Pending::Style => {
                self.style = style_typed(cx.drafting, &value)?.or(self.style);
                self.pending = Pending::Nothing;
                return Ok(Step::Next);
            }
            Pending::Justify => {
                let Value::Option(id) = &value else {
                    return Err("Choose a justification.".to_string());
                };
                let Some((_, _, code)) = JUSTIFY.iter().find(|(i, ..)| *i == id.as_str()) else {
                    return Err("Choose a justification.".to_string());
                };
                self.justify = *code;
                self.pending = Pending::Nothing;
                return Ok(Step::Next);
            }
            Pending::Nothing => {}
        }
        let Some(start) = self.start else {
            match value {
                Value::Point(p) => self.start = Some(p),
                Value::Option(id) if id == "justify" => self.pending = Pending::Justify,
                Value::Option(id) if id == "style" => self.pending = Pending::Style,
                _ => return Err("Give the text's point.".to_string()),
            }
            return Ok(Step::Next);
        };
        if self.two_points() && self.end.is_none() {
            match value {
                Value::Point(p) if p != start => self.end = Some(p),
                Value::Point(_) => {
                    return Err("The baseline needs two different points.".to_string());
                }
                _ => return Err("Give the baseline's other end.".to_string()),
            }
            if self.justify == 3 {
                // An aligned text's height follows from its letters: the
                // layout scales it; the style's or the default is its
                // start.
                let style = style_use(cx.drafting, self.style);
                self.height = Some(style.height_or(default_height(cx.drafting, cx.space)));
            }
            return Ok(Step::Next);
        }
        let fixed = style_use(cx.drafting, self.style).height;
        if self.height.is_none() {
            if fixed > 0.0 {
                self.height = Some(fixed);
            } else {
                match value {
                    Value::Distance(d) if d.is_finite() && d > 0.0 => self.height = Some(d),
                    Value::Distance(_) => return Err("A text's height is more than 0.".to_string()),
                    _ => return Err("Give the text's height.".to_string()),
                }
                return Ok(Step::Next);
            }
        }
        if self.rotation.is_none() && !self.two_points() {
            match value {
                Value::Angle(a) => self.rotation = Some(a),
                _ => return Err("Give the text's rotation angle.".to_string()),
            }
            return Ok(Step::Next);
        }
        match value {
            Value::Text(t) if !t.trim().is_empty() => {
                self.write(&t, cx)?;
                Ok(Step::Next)
            }
            Value::Text(_) | Value::Enter => Ok(Step::Done),
            _ => Err("Type the text.".to_string()),
        }
    }
}

/// A multiline text's attachment, as Multiline Text's Justify asks it
/// (DXF 71).
const ATTACHMENTS: [(&str, &str, u8); 9] = [
    ("tl", "Top left", 1),
    ("tc", "Top center", 2),
    ("tr", "Top right", 3),
    ("ml", "Middle left", 4),
    ("mc", "Middle center", 5),
    ("mr", "Middle right", 6),
    ("bl", "Bottom left", 7),
    ("bc", "Bottom center", 8),
    ("br", "Bottom right", 9),
];

/// What Multiline Text asks besides its corners and text.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum MPending {
    #[default]
    Nothing,
    Height,
    Style,
    Justify,
    SpacingStyle,
    SpacingFactor,
    Rotation,
    Width,
    ColumnType,
    ColumnCount,
    Gutter,
    ColumnHeight,
}

/// The columns Multiline Text's Columns option sets: their kind, count
/// (a static text's), gutter and height (0: as tall as the text needs).
#[derive(Clone, Copy, PartialEq)]
struct ColumnChoice {
    kind: ColumnKind,
    count: u16,
    gutter: f64,
    height: f64,
}

/// The command `mtext`.
#[derive(Default)]
pub struct MTextCommand {
    pending: MPending,
    style: Option<Handle>,
    height: Option<f64>,
    /// DXF 71: 1 top left (the default) to 9 bottom right.
    attachment: Option<u8>,
    spacing_style: SpacingStyle,
    line_spacing: Option<f64>,
    rotation: Option<f64>,
    /// The box's width given by its option instead of the second corner.
    width: Option<f64>,
    /// The columns as they are being asked, then as given.
    columns: Option<ColumnChoice>,
    first: Option<P2>,
    second: Option<P2>,
    /// The text it has written.
    written: Option<Handle>,
}

/// A new run of Multiline Text.
pub fn make_mtext() -> Box<dyn Command> {
    Box::<MTextCommand>::default()
}

/// A length of a text's option: more than 0, or `refusal`.
fn positive_length(value: &Value, refusal: &str) -> Result<f64, String> {
    match value {
        Value::Distance(d) | Value::Number(d) if d.is_finite() && *d > 0.0 => Ok(*d),
        _ => Err(refusal.to_string()),
    }
}

impl MTextCommand {
    fn corner_options(r: Request) -> Request {
        r.option("height", "Height")
            .option("justify", "Justify")
            .option("line_spacing", "Line spacing")
            .option("rotation", "Rotation")
            .option("style", "Style")
            .option("width", "Width")
            .option("columns", "Columns")
    }

    /// The request of an option being asked; None when none is.
    fn pending_request(&self, drafting: &Drafting, space: &SpaceId) -> Option<Request> {
        let height = || {
            self.height.unwrap_or_else(|| {
                style_use(drafting, self.style).height_or(default_height(drafting, space))
            })
        };
        Some(match self.pending {
            MPending::Nothing => return None,
            MPending::Style => style_request(drafting, self.style),
            MPending::Height => Request::new(Ask::Distance, "Height")
                .default(Value::Distance(height()))
                .base(self.first),
            MPending::Justify => {
                let mut r = Request::new(Ask::Choice, "Justification");
                for (id, name, _) in ATTACHMENTS {
                    r = r.option(id, name);
                }
                r
            }
            MPending::SpacingStyle => Request::new(Ask::Choice, "Line spacing type")
                .option("at_least", SpacingStyle::AtLeast.name())
                .option("exactly", SpacingStyle::Exactly.name()),
            MPending::SpacingFactor => Request::new(Ask::Number, "Line spacing factor")
                .default(Value::Number(self.line_spacing.unwrap_or(1.0))),
            MPending::Rotation => Request::new(Ask::Angle, "Rotation angle")
                .default(Value::Angle(self.rotation.unwrap_or(0.0)))
                .base(self.first),
            MPending::Width => Request::new(Ask::Distance, "Width").base(self.first),
            MPending::ColumnType => Request::new(Ask::Choice, "Column type")
                .option("dynamic", "Dynamic")
                .option("static", "Static")
                .option("no_columns", "No columns"),
            MPending::ColumnCount => Request::new(Ask::Number, "Number of columns"),
            MPending::Gutter => Request::new(Ask::Distance, "Gutter width").base(self.first),
            MPending::ColumnHeight => {
                let r = Request::new(Ask::Distance, "Column height").base(self.first);
                // A static text's columns may share its lines evenly.
                match self.columns {
                    Some(c) if c.kind == ColumnKind::Static => r.option("auto", "Auto height"),
                    _ => r,
                }
            }
        })
    }

    /// Takes the value of the option being asked.
    fn take_pending(&mut self, value: Value, cx: &mut Context<'_>) -> Result<(), String> {
        let mut next = MPending::Nothing;
        match self.pending {
            MPending::Nothing => {}
            MPending::Style => self.style = style_typed(cx.drafting, &value)?.or(self.style),
            MPending::Height => {
                self.height = Some(positive_length(&value, "A text's height is more than 0.")?);
            }
            MPending::Justify => {
                let found = match &value {
                    Value::Option(id) => ATTACHMENTS.iter().find(|(i, ..)| *i == id.as_str()),
                    _ => None,
                };
                let (_, _, code) = found.ok_or_else(|| "Choose a justification.".to_string())?;
                self.attachment = Some(*code);
            }
            MPending::SpacingStyle => {
                self.spacing_style = match &value {
                    Value::Option(id) if id == "exactly" => SpacingStyle::Exactly,
                    Value::Option(id) if id == "at_least" => SpacingStyle::AtLeast,
                    _ => return Err("Choose at least or exactly.".to_string()),
                };
                next = MPending::SpacingFactor;
            }
            MPending::SpacingFactor => match value {
                Value::Number(f) if f.is_finite() && (0.25..=4.0).contains(&f) => {
                    self.line_spacing = Some(f);
                }
                _ => return Err("A line spacing factor is from 0.25 to 4.".to_string()),
            },
            MPending::Rotation => match value {
                Value::Angle(a) if a.is_finite() => self.rotation = Some(a),
                _ => return Err("Give the text's rotation angle.".to_string()),
            },
            MPending::Width => {
                let width = positive_length(&value, "A text's width is more than 0.")?;
                self.width = Some(width);
                if let Some(first) = self.first {
                    self.second = Some([first[0] + width, first[1]]);
                }
            }
            MPending::ColumnType => {
                let kind = match &value {
                    Value::Option(id) if id == "dynamic" => ColumnKind::Dynamic,
                    Value::Option(id) if id == "static" => ColumnKind::Static,
                    Value::Option(id) if id == "no_columns" => {
                        self.columns = None;
                        self.pending = MPending::Nothing;
                        return Ok(());
                    }
                    _ => return Err("Choose dynamic, static or no columns.".to_string()),
                };
                self.columns = Some(ColumnChoice {
                    kind,
                    count: 1,
                    gutter: 0.0,
                    height: 0.0,
                });
                next = match kind {
                    ColumnKind::Static => MPending::ColumnCount,
                    ColumnKind::Dynamic => MPending::Gutter,
                };
            }
            MPending::ColumnCount => {
                let count = match value {
                    Value::Number(n) if n.fract() == 0.0 && (2.0..=100.0).contains(&n) => n as u16,
                    _ => return Err("A text has from 2 to 100 static columns.".to_string()),
                };
                if let Some(c) = self.columns.as_mut() {
                    c.count = count;
                }
                next = MPending::Gutter;
            }
            MPending::Gutter => {
                let gutter = match value {
                    Value::Distance(d) | Value::Number(d) if d.is_finite() && d >= 0.0 => d,
                    _ => return Err("A gutter's width is 0 or more.".to_string()),
                };
                if let Some(c) = self.columns.as_mut() {
                    c.gutter = gutter;
                }
                next = MPending::ColumnHeight;
            }
            MPending::ColumnHeight => {
                let dynamic = self.columns.is_some_and(|c| c.kind == ColumnKind::Dynamic);
                let height = match value {
                    Value::Option(id) if id == "auto" && !dynamic => 0.0,
                    v => positive_length(&v, "A column's height is more than 0.")?,
                };
                if let Some(c) = self.columns.as_mut() {
                    c.height = height;
                }
            }
        }
        self.pending = next;
        Ok(())
    }

    /// The columns of a box `width` wide, or why it cannot have them.
    fn columns_in(&self, width: f64) -> Result<Option<Box<Columns>>, String> {
        let Some(c) = self.columns else {
            return Ok(None);
        };
        let count = c.count.max(1);
        let column = match c.kind {
            ColumnKind::Static => (width - c.gutter * f64::from(count - 1)) / f64::from(count),
            ColumnKind::Dynamic => width,
        };
        if !(column.is_finite() && column > 0.0) {
            return Err("The box is too narrow for its columns and their gutters.".to_string());
        }
        Ok(Some(Box::new(Columns {
            kind: c.kind,
            count,
            width: column,
            gutter: c.gutter,
            auto_height: c.kind == ColumnKind::Dynamic,
            reversed: false,
            heights: Vec::new(),
        })))
    }

    /// Writes its first paragraphs, or adds paragraphs to what it wrote.
    fn write(&mut self, typed: &str, cx: &mut Context<'_>) -> Result<(), String> {
        let (Some(a), Some(b)) = (self.first, self.second) else {
            return Err("Give the text's box first.".to_string());
        };
        let text = typed_to_mtext(typed);
        if let Some(h) = self.written {
            let space = cx
                .drafting
                .space_mut(cx.space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            space.modify(h, |e| {
                if let EntityKind::MText(m) = &mut e.kind {
                    m.text.push_str("\\P");
                    m.text.push_str(&text);
                }
            });
            return Ok(());
        }
        let style = style_use(cx.drafting, self.style);
        let height = match self.height {
            Some(h) => h,
            None => style.height_or(default_height(cx.drafting, cx.space)),
        };
        let width = (b[0] - a[0]).abs();
        let columns = self.columns_in(width)?;
        let defined_height = match self.columns {
            Some(c) => c.height,
            None => 0.0,
        };
        // The insertion point is the box's point the attachment names.
        let attachment = self.attachment.unwrap_or(1).clamp(1, 9);
        let (left, top, bottom) = (a[0].min(b[0]), a[1].max(b[1]), a[1].min(b[1]));
        let across = f64::from((attachment - 1) % 3) / 2.0;
        let down = f64::from((attachment - 1) / 3) / 2.0;
        let mtext = MText {
            at: [left + width * across, top - (top - bottom) * down],
            height,
            // A text with columns is as wide as a column, as a file has it.
            width: columns.as_ref().map_or(width, |c| c.width),
            attachment,
            rotation: self.rotation.unwrap_or(0.0),
            style: style.handle,
            text,
            line_spacing: self.line_spacing.unwrap_or(1.0),
            spacing_style: self.spacing_style,
            defined_height,
            mask: None,
            columns,
        };
        self.written = Some(add_to_space(cx, EntityKind::MText(mtext))?);
        Ok(())
    }
}

impl Command for MTextCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        if let Some(r) = self.pending_request(drafting, space) {
            return r;
        }
        match (self.first, self.second) {
            (None, _) => Self::corner_options(Request::new(Ask::Point, "First corner")),
            (Some(first), None) => {
                Self::corner_options(Request::new(Ask::Point, "Opposite corner")).base(Some(first))
            }
            _ if self.written.is_none() => Request::new(Ask::Text, "Text").rich(),
            _ => Request::new(Ask::Text, "Next line").rich(),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.pending != MPending::Nothing {
            self.take_pending(value, cx)?;
            return Ok(Step::Next);
        }
        if self.second.is_none() {
            match value {
                Value::Option(id) => {
                    self.pending = match id.as_str() {
                        "height" => MPending::Height,
                        "justify" => MPending::Justify,
                        "line_spacing" => MPending::SpacingStyle,
                        "rotation" => MPending::Rotation,
                        "style" => MPending::Style,
                        "width" => MPending::Width,
                        "columns" => MPending::ColumnType,
                        _ => return Err("Give a corner of the text's box.".to_string()),
                    };
                }
                Value::Point(p) => match self.first {
                    None => {
                        self.first = Some(p);
                        // A width given before the first corner.
                        if let Some(w) = self.width {
                            self.second = Some([p[0] + w, p[1]]);
                        }
                    }
                    Some(first) if (p[0] - first[0]).abs() > 0.0 => self.second = Some(p),
                    Some(_) => {
                        return Err("The box needs a width: give a corner to the side.".to_string());
                    }
                },
                _ => return Err("Give a corner of the text's box.".to_string()),
            }
            return Ok(Step::Next);
        }
        match value {
            Value::Text(t) if !t.trim().is_empty() => {
                self.write(&t, cx)?;
                Ok(Step::Next)
            }
            Value::Text(_) | Value::Enter => Ok(Step::Done),
            _ => Err("Type the text.".to_string()),
        }
    }
}

#[cfg(test)]
#[path = "draw_text_tests.rs"]
mod tests;
