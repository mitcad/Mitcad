// SPDX-License-Identifier: MIT
//! Break and Break at Point (mitcad#4742). Break takes away the stretch of
//! an object between two points: the point it was picked at is the first
//! unless First point asks for another; a closed object loses the stretch
//! from the first point to the second in its direction (a circle's
//! counter-clockwise). Break at Point splits an open object in two at a
//! point. Each piece keeps the object's properties; the first keeps its
//! handle.

use mitcad_geom2d::geometry::P2;

use super::super::pick::picked;
use super::super::{Ask, Command, Context, Request, Step, Value};
use super::{Shape, entity, replace_with};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// The commands `break` and `break_at_point`.
#[derive(Default)]
pub struct BreakCommand {
    /// Break at Point: one point splits.
    at_point: bool,
    object: Option<Handle>,
    /// The first break point.
    first: Option<P2>,
    /// Whether First point is asking for the first point.
    asking_first: bool,
}

/// A new run of Break.
pub fn make_break() -> Box<dyn Command> {
    Box::<BreakCommand>::default()
}

/// A new run of Break at Point.
pub fn make_break_at_point() -> Box<dyn Command> {
    Box::new(BreakCommand {
        at_point: true,
        ..BreakCommand::default()
    })
}

impl Command for BreakCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.object.is_none() {
            Request::new(Ask::Entity, "Object to break")
        } else if self.at_point {
            Request::new(Ask::Point, "Break point")
        } else if self.asking_first {
            Request::new(Ask::Point, "First break point")
        } else {
            Request::new(Ask::Point, "Second break point").option("first", "First point")
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(object) = self.object else {
            let Some(pick) = picked(&value, cx.drafting, cx.space)? else {
                return Ok(Step::Done);
            };
            let e = entity(cx, pick.handle)?;
            Shape::of(&e.kind)
                .ok_or("Break takes lines, arcs, circles, ellipses, splines and polylines.")?;
            self.object = Some(pick.handle);
            self.first = Some(pick.at);
            return Ok(Step::Next);
        };
        match value {
            Value::Option(id) if id == "first" && !self.at_point => {
                self.asking_first = true;
                Ok(Step::Next)
            }
            Value::Point(p) if self.asking_first => {
                self.first = Some(p);
                self.asking_first = false;
                Ok(Step::Next)
            }
            Value::Point(p) if self.at_point => {
                split(cx, object, p)?;
                Ok(Step::Done)
            }
            Value::Point(p) => {
                let first = self.first.unwrap_or(p);
                take_away(cx, object, first, p)?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

/// Takes away the stretch of an object between two points.
fn take_away(cx: &mut Context<'_>, handle: Handle, first: P2, second: P2) -> Result<(), String> {
    let e = entity(cx, handle)?;
    let shape = Shape::of(&e.kind).ok_or("The object cannot be broken.")?;
    let (u0, u1) = (shape.closest(first).0, shape.closest(second).0);
    let (lo, hi) = shape.domain();
    let eps = 1e-9 * (hi - lo).abs().max(1.0);
    if shape.closed() {
        let gap = (shape.wrap(u1) - shape.wrap(u0)).abs();
        if gap <= eps || (hi - lo) - gap <= eps {
            return Err("A closed object needs two different break points.".to_string());
        }
    }
    let pieces = shape.without(u0, u1);
    if pieces.is_empty() {
        return Err("That would leave nothing of the object.".to_string());
    }
    replace_with(cx, handle, pieces)
}

/// Splits an open object in two at a point.
fn split(cx: &mut Context<'_>, handle: Handle, at: P2) -> Result<(), String> {
    let e = entity(cx, handle)?;
    let shape = Shape::of(&e.kind).ok_or("The object cannot be broken.")?;
    if shape.closed() {
        return Err("A closed object needs two break points: use Break.".to_string());
    }
    let (lo, hi) = shape.domain();
    let u = shape.closest(at).0;
    match (shape.piece(lo, u), shape.piece(u, hi)) {
        (Some(a), Some(b)) => replace_with(cx, handle, vec![a, b]),
        _ => Err("The point is at an end of the object: nothing to split.".to_string()),
    }
}
