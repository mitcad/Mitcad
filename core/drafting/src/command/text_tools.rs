// SPDX-License-Identifier: MIT
//! Text Style and Edit Text (mitcad#4744).
//!
//! - **Text Style** (`STYLE`, alias `ST`): a style's name (a new name
//!   makes a new style, as `Standard` is), then its font, fixed height,
//!   width factor and oblique angle as options until Enter; Current makes
//!   it the style new texts take.
//! - **Edit Text** (`TEXTEDIT`, alias `ED`): one text, multiline text,
//!   multileader or table (then the cell, by a point in it), then its new
//!   text, the old one by default. The view's in-place editor runs it.

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::kinds::MLeaderContent;
use crate::render::annotation::table_cells;
use crate::space::{Drafting, SpaceId};
use crate::text::codes::{mtext_to_typed, typed_to_mtext};
use crate::text::style::TextStyleEdit;

/// What Text Style asks next.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum StyleStep {
    #[default]
    Name,
    Change,
    Font,
    Height,
    Width,
    Oblique,
}

/// The command `text_style`.
#[derive(Default)]
pub struct TextStyleCommand {
    step: StyleStep,
    style: Option<Handle>,
}

/// A new run of Text Style.
pub fn make_text_style() -> Box<dyn Command> {
    Box::<TextStyleCommand>::default()
}

impl TextStyleCommand {
    fn edit(&self, cx: &mut Context<'_>, edit: &TextStyleEdit) -> Result<(), String> {
        let Some(style) = self.style else {
            return Err("Name the text style first.".to_string());
        };
        // Its texts' boxes follow its font and look (mitcad#5015).
        cx.drafting.edit_text_style(style, edit)
    }
}

impl Command for TextStyleCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let style = match self.style {
            Some(h) => drafting.tables.text_style_for(h),
            None => drafting.tables.current_text_style_use(),
        };
        match self.step {
            StyleStep::Name => Request::new(Ask::Text, "Text style name or a new name")
                .default(Value::Text(style.name)),
            StyleStep::Change => Request::new(Ask::Choice, "Change")
                .option("font", "Font")
                .option("height", "Height")
                .option("width", "Width factor")
                .option("oblique", "Oblique angle")
                .option("current", "Current"),
            StyleStep::Font => Request::new(Ask::Text, "Font file or family, . for the sheets'")
                .default(Value::Text(if style.font.is_empty() {
                    ".".to_string()
                } else {
                    style.font
                })),
            StyleStep::Height => Request::new(Ask::Distance, "Height, 0 for each text's own")
                .default(Value::Distance(style.height)),
            StyleStep::Width => Request::new(Ask::Number, "Width factor")
                .default(Value::Number(style.look.width_factor)),
            StyleStep::Oblique => {
                Request::new(Ask::Angle, "Oblique angle").default(Value::Angle(style.look.oblique))
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.step, value) {
            (StyleStep::Name, Value::Text(name)) => {
                let name = name.trim();
                let found = cx.drafting.tables.text_style_named(name);
                let handle = match found {
                    Some(h) => h,
                    None => {
                        let mut seed = cx.drafting.seed;
                        let added = cx.drafting.tables_mut().add_text_style(&mut seed, name);
                        cx.drafting.seed = seed;
                        added?
                    }
                };
                self.style = Some(handle);
                self.step = StyleStep::Change;
                Ok(Step::Next)
            }
            (StyleStep::Name, Value::Enter) => Ok(Step::Done),
            (StyleStep::Name, _) => Err("Type a text style's name.".to_string()),
            (StyleStep::Change, Value::Option(id)) => {
                self.step = match id.as_str() {
                    "font" => StyleStep::Font,
                    "height" => StyleStep::Height,
                    "width" => StyleStep::Width,
                    "oblique" => StyleStep::Oblique,
                    "current" => {
                        let Some(style) = self.style else {
                            return Err("Name the text style first.".to_string());
                        };
                        cx.drafting.tables_mut().set_current_text_style(style)?;
                        StyleStep::Change
                    }
                    _ => return Err("Choose what to change.".to_string()),
                };
                Ok(Step::Next)
            }
            (StyleStep::Change, Value::Enter) => Ok(Step::Done),
            (StyleStep::Change, _) => Err("Choose what to change, or Enter.".to_string()),
            (StyleStep::Font, Value::Text(font)) => {
                let font = font.trim();
                let font = if font == "." { "" } else { font };
                self.edit(
                    cx,
                    &TextStyleEdit {
                        font: Some(font.to_string()),
                        ..TextStyleEdit::default()
                    },
                )?;
                self.step = StyleStep::Change;
                Ok(Step::Next)
            }
            (StyleStep::Height, Value::Distance(h)) => {
                self.edit(
                    cx,
                    &TextStyleEdit {
                        height: Some(h),
                        ..TextStyleEdit::default()
                    },
                )?;
                self.step = StyleStep::Change;
                Ok(Step::Next)
            }
            (StyleStep::Width, Value::Number(w)) => {
                self.edit(
                    cx,
                    &TextStyleEdit {
                        width_factor: Some(w),
                        ..TextStyleEdit::default()
                    },
                )?;
                self.step = StyleStep::Change;
                Ok(Step::Next)
            }
            (StyleStep::Oblique, Value::Angle(a)) => {
                // An angle typed past half a turn is the same slant the
                // other way.
                let a = (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                self.edit(
                    cx,
                    &TextStyleEdit {
                        oblique: Some(a),
                        ..TextStyleEdit::default()
                    },
                )?;
                self.step = StyleStep::Change;
                Ok(Step::Next)
            }
            _ => Err("Give the value asked.".to_string()),
        }
    }
}

/// The command `text_edit`.
#[derive(Default)]
pub struct TextEditCommand {
    target: Option<Handle>,
    /// A table's cell, by its index row by row.
    cell: Option<usize>,
}

/// A new run of Edit Text.
pub fn make_text_edit() -> Box<dyn Command> {
    Box::<TextEditCommand>::default()
}

/// Whether `p` is inside the convex quadrilateral `q`.
fn inside(q: &[P2; 4], p: P2) -> bool {
    let (mut left, mut right) = (false, false);
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if cross > 1e-12 {
            left = true;
        } else if cross < -1e-12 {
            right = true;
        }
    }
    !(left && right)
}

impl TextEditCommand {
    fn entity(&self, drafting: &Drafting, space: &SpaceId) -> Option<Entity> {
        let store = drafting.space(space)?;
        store.get(self.target?).map(|e| (**e).clone())
    }

    /// The text being edited as the user types it.
    fn current(&self, drafting: &Drafting, space: &SpaceId) -> Option<String> {
        Some(match self.entity(drafting, space)?.kind {
            EntityKind::Text(t) => t.text,
            EntityKind::MText(m) => mtext_to_typed(&m.text),
            EntityKind::MLeader(m) => match m.content {
                MLeaderContent::Text { text, .. } => mtext_to_typed(&text),
                _ => String::new(),
            },
            EntityKind::Table(t) => mtext_to_typed(&t.cells.get(self.cell?)?.text),
            _ => return None,
        })
    }
}

impl Command for TextEditCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let Some(entity) = self.entity(drafting, space) else {
            return Request::new(Ask::Selection, "Select a text");
        };
        if matches!(entity.kind, EntityKind::Table(_)) && self.cell.is_none() {
            return Request::new(Ask::Point, "Point in the cell");
        }
        let mut request = Request::new(Ask::Text, "New text");
        // A multiline text's and a multileader's formatting is shown in
        // the editor (mitcad#5222); a single-line text's and a cell's are
        // typed as codes.
        if matches!(entity.kind, EntityKind::MText(_) | EntityKind::MLeader(_)) {
            request = request.rich();
        }
        match self.current(drafting, space) {
            Some(text) if !text.is_empty() => request.default(Value::Text(text)),
            _ => request,
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(target) = self.target else {
            let Value::Selection(handles) = value else {
                return Err("Select a text.".to_string());
            };
            let [handle] = handles.as_slice() else {
                return Err("Select one text.".to_string());
            };
            self.target = Some(*handle);
            let editable = self.entity(cx.drafting, cx.space).is_some_and(|e| {
                matches!(
                    e.kind,
                    EntityKind::Text(_)
                        | EntityKind::MText(_)
                        | EntityKind::Table(_)
                        | EntityKind::MLeader(_)
                )
            });
            if !editable {
                self.target = None;
                return Err(
                    "Select a text, a multiline text, a multileader or a table.".to_string()
                );
            }
            return Ok(Step::Next);
        };
        let Some(entity) = self.entity(cx.drafting, cx.space) else {
            return Err("The text is no longer in the drawing.".to_string());
        };
        if let (EntityKind::Table(t), None) = (&entity.kind, self.cell) {
            let Value::Point(p) = value else {
                return Err("Give a point in the cell.".to_string());
            };
            let found = table_cells(t, &cx.drafting.tables)
                .into_iter()
                .find(|c| inside(&c.corners, p))
                .map(|c| c.index);
            self.cell =
                Some(found.ok_or_else(|| "The point is in no cell of the table.".to_string())?);
            return Ok(Step::Next);
        }
        let typed = match value {
            Value::Text(t) => t,
            Value::Enter => String::new(),
            _ => return Err("Type the text.".to_string()),
        };
        let cell = self.cell;
        let mut refusal = None;
        let space = cx
            .drafting
            .space_mut(cx.space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        space.modify(target, |e| match &mut e.kind {
            EntityKind::Text(t) => {
                if typed.contains('\n') {
                    refusal = Some(
                        "A single-line text has one line: type it without line breaks.".to_string(),
                    );
                } else if typed.trim().is_empty() {
                    refusal = Some("A text needs a letter: erase it instead.".to_string());
                } else {
                    t.text = typed.clone();
                }
            }
            EntityKind::MText(m) => m.text = typed_to_mtext(&typed),
            EntityKind::MLeader(m) => {
                if let MLeaderContent::Text { text, .. } = &mut m.content {
                    *text = typed_to_mtext(&typed);
                }
            }
            EntityKind::Table(t) => {
                if let Some(c) = cell.and_then(|i| t.cells.get_mut(i)) {
                    c.text = typed_to_mtext(&typed);
                }
            }
            _ => {}
        });
        match refusal {
            Some(message) => Err(message),
            None => Ok(Step::Done),
        }
    }
}

#[cfg(test)]
#[path = "text_tools_tests.rs"]
mod tests;
