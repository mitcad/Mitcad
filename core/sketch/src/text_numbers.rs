// SPDX-License-Identifier: MIT
//! A sketch text's numbers as parameters (mitcad#4328): its height, the x
//! and y of its anchor, its angle and its character spacing, each a
//! parameter's name or an expression of parameters (`vitritext`,
//! `dkrulo/2 + dodaybot/2`). An expression becomes the sketch's own
//! parameter of the number (slot `texts[t5].height`, `texts[t5].x`,
//! `texts[t5].y`, `texts[t5].angle`, `texts[t5].spacing`; since mitcad#5708
//! also `texts[t5].line_spacing`, `texts[t5].width_scale` and
//! `texts[t5].frame_margin`); a name is the
//! document's parameter itself. The records are the sketch's
//! `text_numbers` (`{"text": "t5", "of": "height", "value": "d3"}`), kept
//! as a pattern's values are; the text's own number keeps the last value,
//! and the evaluation lays the text out with the parameters' values, so a
//! changed parameter moves or resizes the text.
//!
//! A plain number (`5`, `5 mm`, `30 deg`) is no parameter: the text keeps
//! it as before, and one typed over a formula replaces it. The place (x, y
//! and the angle) is that of a text without a frame or a path; a text in a
//! frame or along a path follows its frame or path instead (the angle of a
//! text in a frame turns the frame, `SketchEdit::turn_text_frame`,
//! mitcad#6990).

use serde::{Deserialize, Serialize};

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::expr::{Expr, Unit, with_decimal_points};
use crate::ids::EntityUid;
use crate::parameters::{ParamId, Parameters};
use crate::values::{ValueInput, resolve_value_as, split_named};
use crate::{SketchText, said};

/// Which number of a text follows a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextNumberKind {
    /// The font size, mm.
    Height,
    /// The anchor's x, mm.
    X,
    /// The anchor's y, mm.
    Y,
    /// The rotation from the sketch's x axis, radians.
    Angle,
    /// The additional character spacing, percent.
    Spacing,
    /// From one baseline to the next, mm; 0 for the font's (mitcad#5708).
    LineSpacing,
    /// The characters' width, percent of the font's (mitcad#5708).
    WidthScale,
    /// A text in a frame: the space kept free inside the frame's sides, mm
    /// (mitcad#5708).
    FrameMargin,
}

impl TextNumberKind {
    /// Every number, in the order the panel shows them.
    pub const ALL: [Self; 8] = [
        Self::Height,
        Self::X,
        Self::Y,
        Self::Angle,
        Self::Spacing,
        Self::LineSpacing,
        Self::WidthScale,
        Self::FrameMargin,
    ];

    /// Its name in commands, queries and slots.
    pub fn field(self) -> &'static str {
        match self {
            Self::Height => "height",
            Self::X => "x",
            Self::Y => "y",
            Self::Angle => "angle",
            Self::Spacing => "spacing",
            Self::LineSpacing => "line_spacing",
            Self::WidthScale => "width_scale",
            Self::FrameMargin => "frame_margin",
        }
    }

    /// Whether it is the place of a text without a frame or a path (its
    /// anchor and its angle), which a frame or a path gives otherwise.
    pub fn placed(self) -> bool {
        matches!(self, Self::X | Self::Y | Self::Angle)
    }

    /// The slot of its parameter: `texts[t5].height`.
    pub fn slot(self, text: EntityUid) -> String {
        format!("texts[t{}].{}", text.0, self.field())
    }

    /// The unit of its parameter: a length in the document's length unit,
    /// an angle in degrees, the spacing a plain number (percent).
    fn unit(self, params: &Parameters) -> Unit {
        match self {
            Self::Height | Self::X | Self::Y | Self::LineSpacing | Self::FrameMargin => {
                Unit::of_length(params.context().default_length_unit)
            }
            Self::Angle => Unit::DEG,
            Self::Spacing | Self::WidthScale => Unit::NONE,
        }
    }

    /// The number of text `t` (mm, radians or percent).
    pub fn get(self, t: &SketchText) -> f64 {
        match self {
            Self::Height => t.height,
            Self::X => t.at[0],
            Self::Y => t.at[1],
            Self::Angle => t.angle,
            Self::Spacing => t.spacing,
            Self::LineSpacing => t.line_spacing,
            Self::WidthScale => t.width_scale,
            Self::FrameMargin => t.frame_margin,
        }
    }

    /// Sets the number of text `t`.
    pub fn set(self, t: &mut SketchText, value: f64) {
        match self {
            Self::Height => t.height = value,
            Self::X => t.at[0] = value,
            Self::Y => t.at[1] = value,
            Self::Angle => t.angle = value,
            Self::Spacing => t.spacing = value,
            Self::LineSpacing => t.line_spacing = value,
            Self::WidthScale => t.width_scale = value,
            Self::FrameMargin => t.frame_margin = value,
        }
    }

    /// Whether `value` can be this number of a text, refused in words: a
    /// finite number, a height greater than zero, a spacing more than
    /// -100 %, a line spacing and a frame margin not negative and a width
    /// scale more than 0 %.
    pub fn check(self, value: f64) -> Result<(), String> {
        if !value.is_finite() {
            return Err(said(
                "a value of a text is not a finite number",
                format!("the text's {} is {value}", self.field()),
            ));
        }
        match self {
            Self::Height if value <= 0.0 => Err(said(
                "the height of a text must be greater than zero",
                format!("the text's height is {value} mm"),
            )),
            Self::Spacing if value <= -100.0 => Err(said(
                "the character spacing of a text must be more than -100 %",
                format!("the text's spacing is {value} percent"),
            )),
            // Line Spacing, Width Scale and Frame Margin (mitcad#5708).
            Self::LineSpacing if value < 0.0 => Err(said(
                "the line spacing of a text cannot be negative",
                format!("the text's line spacing is {value} mm"),
            )),
            Self::WidthScale if value <= 0.0 => Err(said(
                "the width scale of a text must be more than 0 %",
                format!("the text's width scale is {value} percent"),
            )),
            Self::FrameMargin if value < 0.0 => Err(said(
                "the frame margin of a text cannot be negative",
                format!("the text's frame margin is {value} mm"),
            )),
            _ => Ok(()),
        }
    }
}

/// A number of a sketch text that follows a parameter: `{"text": "t5",
/// "of": "height", "value": "d3"}` in a sketch's `text_numbers`. The
/// parameter is the sketch's own one for an expression (its slot
/// [`TextNumberKind::slot`]) or the document's parameter the number names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextNumber<P> {
    #[serde(with = "crate::text_serde")]
    pub text: EntityUid,
    pub of: TextNumberKind,
    pub value: P,
}

impl<P> TextNumber<P> {
    /// The slot of its value: `texts[t5].height`.
    pub fn slot(&self) -> String {
        self.of.slot(self.text)
    }

    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<TextNumber<Q>, E> {
        Ok(TextNumber {
            text: self.text,
            of: self.of,
            value: f(&self.slot(), &self.value)?,
        })
    }
}

/// Whether text `t` is placed by its anchor and angle: no frame and no
/// path.
fn free(t: &SketchText) -> bool {
    t.frame.is_empty() && t.path.is_none()
}

/// The checks of a definition's records (`SketchDef::validate`): each of
/// an existing text, one per text and number.
pub(crate) fn check<P>(numbers: &[TextNumber<P>], texts: &[SketchText]) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for n in numbers {
        if !texts.iter().any(|t| t.id == n.text) {
            return Err(format!("text_numbers: text t{} does not exist", n.text.0));
        }
        if !seen.insert((n.text, n.of)) {
            return Err(format!(
                "text_numbers: the {} of text t{} has two values",
                n.of.field(),
                n.text.0
            ));
        }
    }
    Ok(())
}

impl SketchDef {
    /// The parameter number `of` of text `text` follows, if it follows one.
    pub fn text_number(&self, text: EntityUid, of: TextNumberKind) -> Option<ParamId> {
        self.text_numbers
            .iter()
            .find(|n| n.text == text && n.of == of)
            .map(|n| n.value)
    }

    /// Its texts' numbers that follow parameters set from `value` (mm or
    /// radians; the spacing a plain number), each checked
    /// ([`TextNumberKind::check`]); the place only of a text without a
    /// frame or a path. The evaluation lays the texts out so.
    pub fn apply_text_numbers(
        &mut self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    ) -> Result<(), String> {
        for i in 0..self.text_numbers.len() {
            let (text, of, param) = {
                let n = &self.text_numbers[i];
                (n.text, n.of, n.value)
            };
            let Some(t) = self.texts.iter_mut().find(|t| t.id == text) else {
                continue;
            };
            if of.placed() && !free(t) {
                continue;
            }
            let v = value(param)?;
            of.check(v)?;
            of.set(t, v);
        }
        Ok(())
    }

    /// [`SketchDef::apply_text_numbers`] with the values `params` has now,
    /// where they are valid; a number whose parameter has no valid value
    /// keeps the text's own. For the edits and queries that read the
    /// texts as they are now.
    pub fn refresh_text_numbers(&mut self, params: &Parameters) {
        for i in 0..self.text_numbers.len() {
            let (text, of, param) = {
                let n = &self.text_numbers[i];
                (n.text, n.of, n.value)
            };
            let Some(v) = params
                .value(param)
                .filter(|_| params.text(param).is_none())
                .filter(|v| of.check(*v).is_ok())
            else {
                continue;
            };
            if let Some(t) = self
                .texts
                .iter_mut()
                .find(|t| t.id == text)
                .filter(|t| !of.placed() || free(t))
            {
                of.set(t, v);
            }
        }
    }

    /// Text `t` with its numbers that follow parameters set from the
    /// values `params` has now ([`SketchDef::refresh_text_numbers`]).
    pub fn text_with_numbers(&self, t: &SketchText, params: &Parameters) -> SketchText {
        with_numbers(&self.text_numbers, t, params)
    }
}

/// Text `t` with those of its numbers `numbers` lists set from the values
/// `params` has now, where they are valid (a planar sketch's and a 3D
/// sketch's texts, mitcad#6467).
pub(crate) fn with_numbers(
    numbers: &[TextNumber<ParamId>],
    t: &SketchText,
    params: &Parameters,
) -> SketchText {
    let id = t.id;
    let mut t = t.clone();
    for n in numbers.iter().filter(|n| n.text == id) {
        if n.of.placed() && !free(&t) {
            continue;
        }
        if let Some(v) = params
            .value(n.value)
            .filter(|_| params.text(n.value).is_none())
            .filter(|v| n.of.check(*v).is_ok())
        {
            n.of.set(&mut t, v);
        }
    }
    t
}

/// The number a plain number typed as text gives (`5`, `5 mm`, `30 deg`,
/// with a decimal comma too): mm or radians, in `unit`'s units where it
/// has none. None for anything else: a parameter, an expression of
/// parameters, `name = expression`.
fn plain_number(params: &Parameters, text: &str, unit: Unit) -> Option<Result<f64, String>> {
    let parsed = Expr::parse(&with_decimal_points(text)).ok()?;
    if !parsed.is_plain_number() {
        return None;
    }
    Some(
        parsed
            .eval_as(params.table(), &params.context(), unit)
            .map(|q| q.value)
            .map_err(|e| e.to_string()),
    )
}

impl SketchEdit<'_> {
    /// Sets number `of` of text `id` (mitcad#4328): a number (mm, radians,
    /// percent) or a plain number typed as text (`5 mm`) is the text's own
    /// and stops it following a parameter; a parameter's name or an
    /// expression of parameters makes the number follow it (as the
    /// sketch's own parameter for an expression, or a changed expression of
    /// the own one it has). Refused in words for a value the text cannot
    /// have ([`TextNumberKind::check`]).
    pub fn set_text_number(
        &mut self,
        id: EntityUid,
        of: TextNumberKind,
        value: &ValueInput,
    ) -> Result<(), String> {
        let Some(at) = self.def.texts.iter().position(|t| t.id == id) else {
            return Err(format!("text t{} does not exist", id.0));
        };
        let old = self
            .def
            .text_numbers
            .iter()
            .position(|n| n.text == id && n.of == of);
        let unit = of.unit(self.params);
        let slot = of.slot(id);
        let number = match value {
            ValueInput::Number(v) => Some(*v),
            ValueInput::Name(text) => match plain_number(self.params, text, unit) {
                Some(v) => Some(v.map_err(|e| format!("{slot}: {e}"))?),
                None => None,
            },
        };
        if let Some(v) = number {
            of.check(v)?;
            if let Some(i) = old {
                self.def.text_numbers.remove(i);
            }
            of.set(&mut self.def.texts[at], v);
            return Ok(());
        }
        let comment = format!("{} t{} {}", self.owner_name(), id.0, of.field());
        let old_param = old.map(|i| self.def.text_numbers[i].value);
        let owner = self.owner();
        let (param, created) = resolve_value_as(
            self.params,
            &slot,
            Some(unit),
            value,
            owner,
            &comment,
            old_param.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let v = self
            .params
            .value(param)
            .ok_or_else(|| format!("{slot}: the parameter has no value"))?;
        of.check(v)?;
        self.report.parameters.extend(created);
        match old {
            Some(i) => self.def.text_numbers[i].value = param,
            None => self.def.text_numbers.push(TextNumber {
                text: id,
                of,
                value: param,
            }),
        }
        of.set(&mut self.def.texts[at], v);
        Ok(())
    }

    /// The number `value` gives number `of` now (mm, radians, percent),
    /// checked, without making a parameter: a frame's turn as a new text
    /// in a frame is drawn.
    pub fn text_number_value(&self, of: TextNumberKind, value: &ValueInput) -> Result<f64, String> {
        let v = match value {
            ValueInput::Number(n) => *n,
            ValueInput::Name(text) => {
                let expression = split_named(text).map_or(text.as_str(), |(_, rest)| rest);
                let parsed = Expr::parse(&with_decimal_points(expression))
                    .map_err(|e| format!("{}: {e}", of.field()))?;
                parsed
                    .eval_as(
                        self.params.table(),
                        &self.params.context(),
                        of.unit(self.params),
                    )
                    .map_err(|e| format!("{}: {e}", of.field()))?
                    .value
            }
        };
        of.check(v)?;
        Ok(v)
    }

    /// Whether `value` follows parameters: a parameter's name, an
    /// expression of parameters or `name = expression`, not a number or a
    /// plain number typed as text.
    pub(crate) fn follows_parameters(&self, value: &ValueInput) -> bool {
        match value {
            ValueInput::Number(_) => false,
            ValueInput::Name(text) => plain_number(self.params, text, Unit::DEG).is_none(),
        }
    }

    /// Stops the place of text `id` (its x, y and angle) following
    /// parameters: for a text put in a frame or on a path, which places it.
    pub fn drop_placed_text_numbers(&mut self, id: EntityUid) {
        self.def
            .text_numbers
            .retain(|n| n.text != id || !n.of.placed());
    }

    /// Which of text `id`'s x, y and angle follow parameters: a move or a
    /// drag leaves those where the parameters put them.
    pub fn held_text_place(&self, id: EntityUid) -> [bool; 3] {
        let held = |of| self.def.text_number(id, of).is_some();
        [
            held(TextNumberKind::X),
            held(TextNumberKind::Y),
            held(TextNumberKind::Angle),
        ]
    }
}
