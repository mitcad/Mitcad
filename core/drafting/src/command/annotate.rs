// SPDX-License-Identifier: MIT
//! Leader, Multileader and Table (mitcad#4744).
//!
//! - **Leader** (`LEADER`, alias `LE`): points from the arrowhead on until
//!   Enter, then an optional text at its last point, a multiline text
//!   the leader points from.
//! - **Multileader** (`MULTILEADER`, alias `MLD`): the arrowhead's point,
//!   the landing's, then the text, in the drawing's first multileader
//!   style when it has one.
//! - **Table** (`ACAD_TABLE`, alias `TB`): its top left corner, its
//!   columns and rows, then each cell's text in turn (Enter leaves a cell
//!   empty, Esc the rest), in the drawing's first table style when it has
//!   one.
//!
//! All three write their texts in the current text style.

use mitcad_geom2d::geometry::P2;

use super::draw_text::{add_to_space, default_height};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{EntityKind, Leader, MText};
use crate::handle::Handle;
use crate::kinds::{MLeader, MLeaderBranch, MLeaderContent, TableCell, TableEntity};
use crate::space::{Drafting, SpaceId};
use crate::text::codes::typed_to_mtext;

/// The most cells a table takes.
pub const MAX_TABLE_CELLS: usize = 10_000;

/// The new text height of the current text style in `space`.
fn text_height(drafting: &Drafting, space: &SpaceId) -> f64 {
    drafting
        .tables
        .current_text_style_use()
        .height_or(default_height(drafting, space))
}

/// Which way a text goes from the end of a line from `from` to `to`:
/// 1 to the right, -1 to the left.
fn side(from: P2, to: P2) -> f64 {
    if to[0] < from[0] { -1.0 } else { 1.0 }
}

/// The command `leader`.
#[derive(Default)]
pub struct LeaderCommand {
    points: Vec<P2>,
    /// The leader drawn once its points are given.
    leader: Option<Handle>,
}

/// A new run of Leader.
pub fn make_leader() -> Box<dyn Command> {
    Box::<LeaderCommand>::default()
}

impl Command for LeaderCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.leader.is_some() {
            return Request::new(Ask::Text, "Annotation text").rich();
        }
        match self.points.last() {
            None => Request::new(Ask::Point, "Arrowhead point"),
            Some(last) => Request::new(Ask::Point, "Next point").base(Some(*last)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if let Some(leader) = self.leader {
            let typed = match value {
                Value::Text(t) if !t.trim().is_empty() => t,
                Value::Text(_) | Value::Enter => return Ok(Step::Done),
                _ => return Err("Type the text.".to_string()),
            };
            let (from, end) = match self.points.as_slice() {
                [.., a, b] => (*a, *b),
                _ => return Ok(Step::Done),
            };
            let height = text_height(cx.drafting, cx.space);
            let dir = side(from, end);
            let style = cx.drafting.tables.current_text_style_use();
            let mtext = MText {
                at: [end[0] + dir * height / 2.0, end[1]],
                height,
                width: 0.0,
                // Middle left, or middle right on the left.
                attachment: if dir > 0.0 { 4 } else { 6 },
                rotation: 0.0,
                style: style.handle,
                text: typed_to_mtext(&typed),
                line_spacing: 1.0,
                ..Default::default()
            };
            let text = add_to_space(cx, EntityKind::MText(mtext))?;
            if let Some(space) = cx.drafting.space_mut(cx.space) {
                space.modify(leader, |e| {
                    if let EntityKind::Leader(l) = &mut e.kind {
                        l.annotation = Some(text);
                    }
                });
            }
            return Ok(Step::Done);
        }
        match value {
            Value::Point(p) => {
                if self.points.last() == Some(&p) {
                    return Err("Give a point away from the last one.".to_string());
                }
                self.points.push(p);
                Ok(Step::Next)
            }
            Value::Enter if self.points.len() >= 2 => {
                let leader = Leader {
                    vertices: self.points.clone(),
                    arrow: true,
                    spline: false,
                    style: cx.drafting.tables.current_dim_style,
                    annotation: None,
                    hookline: false,
                    extra: Vec::new(),
                };
                self.leader = Some(add_to_space(cx, EntityKind::Leader(leader))?);
                Ok(Step::Next)
            }
            Value::Enter if self.points.is_empty() => Ok(Step::Done),
            Value::Enter => Err("A leader needs a second point.".to_string()),
            _ => Err("Give a point.".to_string()),
        }
    }

    /// While its points are given (mitcad#5542): the leader through them
    /// and the pointer, which it draws only at Enter.
    fn preview(&self, value: &Value, cx: &mut Context<'_>) -> Option<Result<(), String>> {
        if self.leader.is_some() {
            return None;
        }
        let Value::Point(p) = value else {
            return None;
        };
        if self.points.is_empty() || self.points.last() == Some(p) {
            return Some(Ok(()));
        }
        let mut vertices = self.points.clone();
        vertices.push(*p);
        let leader = Leader {
            vertices,
            arrow: true,
            spline: false,
            style: cx.drafting.tables.current_dim_style,
            annotation: None,
            hookline: false,
            extra: Vec::new(),
        };
        Some(add_to_space(cx, EntityKind::Leader(leader)).map(|_| ()))
    }
}

/// The command `mleader`.
#[derive(Default)]
pub struct MLeaderCommand {
    tip: Option<P2>,
    landing: Option<P2>,
}

/// A new run of Multileader.
pub fn make_mleader() -> Box<dyn Command> {
    Box::<MLeaderCommand>::default()
}

impl MLeaderCommand {
    fn write(&self, typed: &str, cx: &mut Context<'_>) -> Result<(), String> {
        let (Some(tip), Some(landing)) = (self.tip, self.landing) else {
            return Err("Give the leader's points first.".to_string());
        };
        let tables = &cx.drafting.tables;
        let style = tables.mleader_styles.iter().next().cloned();
        let text_style = style.as_ref().and_then(|s| s.text_style).map_or_else(
            || tables.current_text_style_use(),
            |h| tables.text_style_for(h),
        );
        let asked = text_height(cx.drafting, cx.space);
        let positive = |v: Option<f64>| v.filter(|v| v.is_finite() && *v > 0.0);
        let height = positive(style.as_ref().map(|s| s.text_height))
            .unwrap_or_else(|| text_style.height_or(asked));
        let arrow_size = positive(style.as_ref().map(|s| s.arrow_size)).unwrap_or(height);
        let dogleg_length = positive(style.as_ref().map(|s| s.dogleg_length)).unwrap_or(height);
        let gap = positive(style.as_ref().map(|s| s.landing_gap)).unwrap_or(height * 0.8);
        let dir = side(tip, landing);
        let content = MLeaderContent::Text {
            text: typed_to_mtext(typed),
            at: [landing[0] + dir * (dogleg_length + gap), landing[1]],
            height,
            style: text_style.handle,
            width: 0.0,
            attachment: if dir > 0.0 { 4 } else { 6 },
            rotation: 0.0,
        };
        let mleader = MLeader {
            style: style.as_ref().map_or(Handle::NONE, |s| s.handle),
            leader_type: 1,
            landing: true,
            dogleg: true,
            arrow: style.as_ref().and_then(|s| s.arrow),
            arrow_size,
            landing_gap: gap,
            scale: 1.0,
            content,
            leaders: vec![MLeaderBranch {
                landing,
                direction: [dir, 0.0],
                dogleg_length,
                lines: vec![vec![tip]],
            }],
            extra: Vec::new(),
        };
        add_to_space(cx, EntityKind::MLeader(Box::new(mleader)))?;
        Ok(())
    }
}

impl Command for MLeaderCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match (self.tip, self.landing) {
            (None, _) => Request::new(Ask::Point, "Arrowhead point"),
            (Some(tip), None) => Request::new(Ask::Point, "Landing point").base(Some(tip)),
            _ => Request::new(Ask::Text, "Text").rich(),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.tip, self.landing, value) {
            (None, _, Value::Point(p)) => {
                self.tip = Some(p);
                Ok(Step::Next)
            }
            (Some(tip), None, Value::Point(p)) => {
                if p == tip {
                    return Err("Give the landing away from the arrowhead.".to_string());
                }
                self.landing = Some(p);
                Ok(Step::Next)
            }
            (Some(_), Some(_), Value::Text(t)) => {
                self.write(&t, cx)?;
                Ok(Step::Done)
            }
            (Some(_), Some(_), Value::Enter) => {
                self.write("", cx)?;
                Ok(Step::Done)
            }
            (None, _, Value::Enter) => Ok(Step::Done),
            (_, Some(_), _) => Err("Type the text.".to_string()),
            _ => Err("Give a point.".to_string()),
        }
    }
}

/// The command `table`.
#[derive(Default)]
pub struct TableCommand {
    at: Option<P2>,
    columns: Option<usize>,
    rows: Option<usize>,
    table: Option<Handle>,
    /// The next cell to fill, row by row.
    next: usize,
}

/// A new run of Table.
pub fn make_table() -> Box<dyn Command> {
    Box::<TableCommand>::default()
}

/// A count typed for a table: a whole number from 1.
fn count(value: &Value, what: &str) -> Result<usize, String> {
    match value {
        Value::Number(n) if n.fract() == 0.0 && *n >= 1.0 && *n <= MAX_TABLE_CELLS as f64 => {
            Ok(*n as usize)
        }
        _ => Err(format!("The {what} are a whole number from 1.")),
    }
}

impl TableCommand {
    /// Adds the table, its cells empty.
    fn add(&mut self, cx: &mut Context<'_>) -> Result<(), String> {
        let (Some(at), Some(columns), Some(rows)) = (self.at, self.columns, self.rows) else {
            return Err("Give the table's corner, columns and rows first.".to_string());
        };
        if columns * rows > MAX_TABLE_CELLS {
            return Err(format!(
                "A table has at most {MAX_TABLE_CELLS} cells: give fewer rows."
            ));
        }
        let tables = &cx.drafting.tables;
        let style = tables.table_styles.iter().next().cloned();
        let data_height = style
            .as_ref()
            .and_then(|s| s.cells.first())
            .map(|c| c.text_height)
            .filter(|h| h.is_finite() && *h > 0.0);
        let height = data_height.unwrap_or_else(|| text_height(cx.drafting, cx.space));
        // Without a style a cell's text is a third of its row; with one,
        // the style's height inside its margins.
        let row = match style.as_ref() {
            Some(s) if s.vertical_margin.is_finite() && s.vertical_margin >= 0.0 => {
                (height + 2.0 * s.vertical_margin).max(height * 1.5)
            }
            _ => height * 3.0,
        };
        let table = TableEntity {
            block: None,
            at,
            direction: [1.0, 0.0],
            style: style.as_ref().map_or(Handle::NONE, |s| s.handle),
            row_heights: vec![row; rows],
            column_widths: vec![height * 10.0; columns],
            cells: vec![
                TableCell {
                    kind: 1,
                    text: String::new(),
                    span: [1, 1],
                    merged: false,
                    block: None,
                    rotation: 0.0,
                };
                columns * rows
            ],
            extra: Vec::new(),
        };
        self.table = Some(add_to_space(cx, EntityKind::Table(Box::new(table)))?);
        Ok(())
    }
}

impl Command for TableCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match (self.at, self.columns, self.rows) {
            (None, ..) => Request::new(Ask::Point, "Top left corner"),
            (Some(_), None, _) => Request::new(Ask::Number, "Columns").default(Value::Number(3.0)),
            (Some(_), Some(_), None) => {
                Request::new(Ask::Number, "Rows").default(Value::Number(4.0))
            }
            (Some(_), Some(columns), Some(_)) => {
                let (r, c) = (self.next / columns.max(1), self.next % columns.max(1));
                Request::new(
                    Ask::Text,
                    &format!("Text of row {}, column {}", r + 1, c + 1),
                )
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.at, self.columns, self.rows) {
            (None, ..) => match value {
                Value::Point(p) => {
                    self.at = Some(p);
                    Ok(Step::Next)
                }
                Value::Enter => Ok(Step::Done),
                _ => Err("Give the table's top left corner.".to_string()),
            },
            (Some(_), None, _) => {
                self.columns = Some(count(&value, "columns")?);
                Ok(Step::Next)
            }
            (Some(_), Some(_), None) => {
                self.rows = Some(count(&value, "rows")?);
                self.add(cx)?;
                Ok(Step::Next)
            }
            (Some(_), Some(columns), Some(rows)) => {
                let text = match value {
                    Value::Text(t) => t,
                    Value::Enter => String::new(),
                    _ => return Err("Type the cell's text.".to_string()),
                };
                if let (Some(table), false) = (self.table, text.trim().is_empty()) {
                    let index = self.next;
                    let text = typed_to_mtext(&text);
                    if let Some(space) = cx.drafting.space_mut(cx.space) {
                        space.modify(table, |e| {
                            if let EntityKind::Table(t) = &mut e.kind
                                && let Some(cell) = t.cells.get_mut(index)
                            {
                                cell.text = text;
                            }
                        });
                    }
                }
                self.next += 1;
                if self.next >= columns * rows {
                    Ok(Step::Done)
                } else {
                    Ok(Step::Next)
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "annotate_tests.rs"]
mod tests;
