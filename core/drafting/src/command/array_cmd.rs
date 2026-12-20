// SPDX-License-Identifier: MIT
//! Array (mitcad#4741): copies of a selection in rows and columns, round a
//! center, or along a path curve, each copy an entity of its own (the
//! sketch's pattern rules, `core/sketch/src/modify.rs`, are the
//! specification of the spacing). The whole array is one undo step.
//!
//! - Rectangular: rows along y, columns along x, the selection the first
//!   item; a negative distance goes the other way.
//! - Polar: the items round a center over an angle to fill (a full turn:
//!   spaced by a whole turn over their number; less: the first and the
//!   last at its ends), turned with it or only moved.
//! - Path: the items evenly spaced by length along the path from its start
//!   to its end (a closed path: round it), the base point of the selection
//!   on the path, turned with the path's direction or only moved; the
//!   selection stays where it is.

use std::f64::consts::TAU;

use mitcad_geom2d::geometry::{P2, sub};

use super::modify_cmds::{check_for, probe_turn};
use super::select::Selecting;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::handle::Handle;
use crate::modify;
use crate::space::{Drafting, SpaceId};
use crate::transform::Similarity;

/// The most entities an array makes.
pub const MAX_ARRAY_ENTITIES: usize = 100_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Select,
    Kind,
    Rows,
    Columns,
    RowSpacing,
    ColumnSpacing,
    Center,
    Items,
    Fill,
    Rotate,
    Path,
    PathBase,
    PathItems,
    PathAlign,
}

/// The command `array`.
#[derive(Default)]
pub struct ArrayCommand {
    sel: Selecting,
    stage: Stage,
    rows: usize,
    columns: usize,
    row_spacing: f64,
    center: P2,
    items: usize,
    fill: f64,
    path: Option<Handle>,
    base: P2,
}

pub fn make_array() -> Box<dyn Command> {
    Box::<ArrayCommand>::default()
}

/// A count typed: a whole number from `least` on.
fn count(value: f64, least: usize, what: &str) -> Result<usize, String> {
    if value.is_finite() && value.fract() == 0.0 && value >= least as f64 {
        Ok(value as usize)
    } else {
        Err(format!(
            "The number of {what} is a whole number from {least} on: give another."
        ))
    }
}

impl ArrayCommand {
    /// Refused when `copies` copies of the selection make too many
    /// entities.
    fn fits(&self, copies: usize) -> Result<(), String> {
        if copies.saturating_mul(self.sel.handles.len()) > MAX_ARRAY_ENTITIES {
            return Err(format!(
                "An array of more than {MAX_ARRAY_ENTITIES} entities is refused: give fewer items."
            ));
        }
        Ok(())
    }

    fn copy(&self, m: &Similarity, cx: &mut Context<'_>) -> Result<(), String> {
        modify::transform(cx.drafting, cx.space, &self.sel.handles, m, true).map(|_| ())
    }

    fn rectangular(&self, column_spacing: f64, cx: &mut Context<'_>) -> Result<Step, String> {
        for row in 0..self.rows {
            for column in 0..self.columns {
                if row == 0 && column == 0 {
                    continue;
                }
                let by = [
                    column as f64 * column_spacing,
                    row as f64 * self.row_spacing,
                ];
                self.copy(&Similarity::translation(by), cx)?;
            }
        }
        Ok(Step::Done)
    }

    fn polar(&self, rotate: bool, cx: &mut Context<'_>) -> Result<Step, String> {
        let n = self.items;
        let step = if self.fill.abs() >= TAU - 1e-9 {
            self.fill / n as f64
        } else {
            self.fill / (n - 1) as f64
        };
        // Moved only: the middle of the selection goes round.
        let middle = modify::selection_extent(cx.drafting, cx.space, &self.sel.handles)
            .map_or(self.center, |r| r.center());
        for k in 1..n {
            let turn = Similarity::rotation(self.center, step * k as f64);
            let m = if rotate {
                turn
            } else {
                Similarity::translation(sub(turn.apply(middle), middle))
            };
            self.copy(&m, cx)?;
        }
        Ok(Step::Done)
    }

    /// The path's places for `items` items.
    fn stations(
        &self,
        drafting: &Drafting,
        space: &SpaceId,
        items: usize,
    ) -> Result<Vec<(P2, f64)>, String> {
        let path = self
            .path
            .and_then(|h| drafting.space(space)?.get(h).cloned())
            .ok_or_else(|| "The path is not in this space: pick another.".to_string())?;
        modify::path_stations(&path.kind, items)
    }

    fn along_path(&self, align: bool, cx: &mut Context<'_>) -> Result<Step, String> {
        let stations = self.stations(cx.drafting, cx.space, self.items)?;
        let Some(&(_, first)) = stations.first() else {
            return Ok(Step::Done);
        };
        for (at, angle) in stations {
            let mut m = Similarity::translation(sub(at, self.base));
            if align {
                m = m.then(&Similarity::rotation(at, angle - first));
            }
            self.copy(&m, cx)?;
        }
        Ok(Step::Done)
    }
}

fn yes_no(prompt: &str) -> Request {
    Request::new(Ask::Choice, prompt)
        .option("yes", "Yes")
        .option("no", "No")
        .default(Value::Option("yes".to_string()))
}

impl Command for ArrayCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Stage::Select => self.sel.request("Select entities to array"),
            Stage::Kind => Request::new(Ask::Choice, "Array type")
                .option("rectangular", "Rectangular")
                .option("polar", "Polar")
                .option("path", "Path"),
            Stage::Rows => Request::new(Ask::Number, "Number of rows"),
            Stage::Columns => Request::new(Ask::Number, "Number of columns"),
            Stage::RowSpacing => Request::new(Ask::Distance, "Distance between rows"),
            Stage::ColumnSpacing => Request::new(Ask::Distance, "Distance between columns"),
            Stage::Center => Request::new(Ask::Point, "Center point of the array"),
            Stage::Items | Stage::PathItems => Request::new(Ask::Number, "Number of items"),
            Stage::Fill => Request::new(Ask::Angle, "Angle to fill")
                .base(Some(self.center))
                .option("full", "Full turn")
                .default(Value::Option("full".to_string())),
            Stage::Rotate => yes_no("Rotate the items as they are copied?"),
            Stage::Path => Request::new(Ask::Selection, "Select the path curve"),
            Stage::PathBase => Request::new(Ask::Point, "Base point"),
            Stage::PathAlign => yes_no("Align the items to the path?"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Stage::Select, value) => {
                // Copies of what copies; a polar array may turn them.
                let check = check_for(probe_turn(), true);
                self.sel.take(value, cx.drafting, cx.space, check)?;
                self.stage = Stage::Kind;
                Ok(Step::Next)
            }
            (Stage::Kind, Value::Option(id)) => {
                self.stage = match id.as_str() {
                    "rectangular" => Stage::Rows,
                    "polar" => Stage::Center,
                    _ => Stage::Path,
                };
                Ok(Step::Next)
            }
            (Stage::Kind, _) => Err("Choose Rectangular, Polar or Path.".to_string()),
            (Stage::Rows, Value::Number(n)) => {
                self.rows = count(n, 1, "rows")?;
                self.stage = Stage::Columns;
                Ok(Step::Next)
            }
            (Stage::Columns, Value::Number(n)) => {
                let columns = count(n, 1, "columns")?;
                let items = self.rows.saturating_mul(columns);
                if items < 2 {
                    return Err("An array has two items at least: give more columns.".to_string());
                }
                self.fits(items - 1)?;
                self.columns = columns;
                self.stage = if self.rows > 1 {
                    Stage::RowSpacing
                } else {
                    Stage::ColumnSpacing
                };
                Ok(Step::Next)
            }
            (Stage::RowSpacing, Value::Distance(d) | Value::Number(d)) => {
                self.row_spacing = d;
                if self.columns > 1 {
                    self.stage = Stage::ColumnSpacing;
                    Ok(Step::Next)
                } else {
                    self.rectangular(0.0, cx)
                }
            }
            (Stage::ColumnSpacing, Value::Distance(d) | Value::Number(d)) => {
                self.rectangular(d, cx)
            }
            (Stage::Center | Stage::PathBase, Value::Point(p)) => {
                if self.stage == Stage::Center {
                    self.center = p;
                    self.stage = Stage::Items;
                } else {
                    self.base = p;
                    self.stage = Stage::PathItems;
                }
                Ok(Step::Next)
            }
            (Stage::Items, Value::Number(n)) => {
                let items = count(n, 2, "items")?;
                self.fits(items - 1)?;
                self.items = items;
                self.stage = Stage::Fill;
                Ok(Step::Next)
            }
            (Stage::Fill, Value::Angle(a)) => {
                if !a.is_finite() || a == 0.0 {
                    return Err("An angle to fill is not 0: give another.".to_string());
                }
                self.fill = a;
                self.stage = Stage::Rotate;
                Ok(Step::Next)
            }
            (Stage::Fill, Value::Option(_) | Value::Enter) => {
                self.fill = TAU;
                self.stage = Stage::Rotate;
                Ok(Step::Next)
            }
            (Stage::Rotate, Value::Option(id)) => self.polar(id == "yes", cx),
            (Stage::Path, Value::Selection(picked)) => {
                let Some(path) = picked.first().copied() else {
                    return Err("Pick the path in the view.".to_string());
                };
                self.path = Some(path);
                // Refused here when it is no curve with ends.
                if let Err(why) = self.stations(cx.drafting, cx.space, 2) {
                    self.path = None;
                    return Err(why);
                }
                self.stage = Stage::PathBase;
                Ok(Step::Next)
            }
            (Stage::PathItems, Value::Number(n)) => {
                let items = count(n, 1, "items")?;
                self.fits(items)?;
                self.items = items;
                self.stage = Stage::PathAlign;
                Ok(Step::Next)
            }
            (Stage::PathAlign, Value::Option(id)) => self.along_path(id == "yes", cx),
            (Stage::Rotate | Stage::PathAlign, _) => Err("Choose Yes or No.".to_string()),
            (Stage::Path, _) => Err("Pick the path in the view.".to_string()),
            (Stage::Center | Stage::PathBase, _) => Err("Give a point.".to_string()),
            (Stage::Rows | Stage::Columns | Stage::Items | Stage::PathItems, _) => {
                Err("Type a whole number.".to_string())
            }
            (Stage::RowSpacing | Stage::ColumnSpacing, _) => Err("Type a distance.".to_string()),
            (Stage::Fill, _) => Err("Type an angle, or click its direction.".to_string()),
        }
    }
}
