// SPDX-License-Identifier: MIT
//! Sketch Mode's Dimension (mitcad#5926): the Design workspace's sketch
//! Dimension on the drawing's own entities and constraints
//! ([`crate::constraint`]), as the Model tab's Sketch Mode offers it.
//!
//! - **What it measures, by what is picked:** a line (or a polyline's
//!   straight segment) its length, a circle its diameter, an arc (or a
//!   polyline's arc segment) its radius; a second line clicked where the
//!   dimension would be placed the angle between the two; *Points* the
//!   distance between two points picked.
//! - **Where its label goes:** the point clicked after the picks.
//! - **Its value:** a number in the drawing's unit (degrees for an angle)
//!   or an expression of the drawing's other dimensional constraints and
//!   the design's parameters; Enter keeps the value as drawn.
//!
//! The constraint it adds drives the geometry as Dimensional Constraint's
//! (`DCON`) does, but always in the annotational form
//! ([`Form::Annotational`]): drawn as a dimension of the current dimension
//! style, plotted, and shown by the model space views on the sheets at
//! their scales with its true value (the exception Sketch Mode makes to the
//! dynamic form DCON gives by default).

use mitcad_geom2d::geometry::P2;

use super::constraint_cmds::standing;
use super::pick::picked_of;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::constraint::build::{nearest_curve_part, nearest_point_part, part_circle, part_line};
use crate::constraint::expression::number_text;
use crate::constraint::{self, Form, Kind, NewConstraint, Ref};
use crate::space::{Drafting, SpaceId};

/// The first pick: a line, a circle, an arc or a polyline's segment.
const MEASURED_TYPES: &[&str] = &["LINE", "CIRCLE", "ARC", "LWPOLYLINE"];
/// The second line of an angle: a line or a polyline's straight segment.
const STRAIGHT_TYPES: &[&str] = &["LINE", "LWPOLYLINE"];

/// The command `sketch_dimension`.
#[derive(Default)]
pub struct SketchDimensionCommand {
    /// What the picks give: Aligned, Angular, Radius or Diameter.
    kind: Option<Kind>,
    /// Points was chosen: two points are picked.
    points: bool,
    refs: Vec<Ref>,
    /// Where the label goes, once clicked.
    place: Option<P2>,
    /// The picks are done and the label placed: the value is asked, its
    /// default the value as drawn.
    measured: Option<f64>,
    note: Option<String>,
}

pub fn make_sketch_dimension() -> Box<dyn Command> {
    Box::<SketchDimensionCommand>::default()
}

impl SketchDimensionCommand {
    /// Whether a pick is still wanted before the label is placed.
    fn picking(&self) -> bool {
        if self.points || self.kind == Some(Kind::Angular) {
            self.refs.len() < 2
        } else {
            self.refs.is_empty()
        }
    }

    /// A line picked alone: the placement step takes a second line for an
    /// angle.
    fn one_line(&self) -> bool {
        self.kind == Some(Kind::Aligned) && !self.points && self.refs.len() == 1
    }

    /// The object picked and the part of it nearest to the pick, as a
    /// curve; refused in words when it has none.
    fn curve(value: &Value, cx: &Context<'_>, types: &[&str]) -> Result<Ref, String> {
        let pick = picked_of(value, cx.drafting, cx.space, types)?
            .ok_or("Pick a line, a circle or an arc.")?;
        let kind = &cx
            .drafting
            .space(cx.space)
            .and_then(|s| s.get(pick.handle))
            .ok_or("The picked object is not in this space.")?
            .kind;
        let part = nearest_curve_part(kind, pick.at)
            .ok_or("Pick a line, a circle, an arc or a polyline's segment.")?;
        Ok(Ref::new(pick.handle, part))
    }

    /// The point of the object picked nearest to the pick.
    fn point(value: &Value, cx: &Context<'_>) -> Result<Ref, String> {
        let pick = picked_of(value, cx.drafting, cx.space, &[])?.ok_or("Pick an object.")?;
        let kind = &cx
            .drafting
            .space(cx.space)
            .and_then(|s| s.get(pick.handle))
            .ok_or("The picked object is not in this space.")?
            .kind;
        let part = nearest_point_part(kind, pick.at)
            .ok_or("This object has no point to dimension: pick another.")?;
        Ok(Ref::new(pick.handle, part))
    }

    /// What a curve part is measured by: a line its length, a circle its
    /// diameter, an arc its radius.
    fn kind_of(r: &Ref, cx: &Context<'_>) -> Result<Kind, String> {
        let kind = &cx
            .drafting
            .space(cx.space)
            .and_then(|s| s.get(r.entity))
            .ok_or("The picked object is not in this space.")?
            .kind;
        if part_line(kind, r.part).is_some() {
            return Ok(Kind::Aligned);
        }
        match part_circle(kind, r.part) {
            Some((_, _, Some(_))) => Ok(Kind::Radius),
            Some((_, _, None)) => Ok(Kind::Diameter),
            None => Err("Pick a line, a circle, an arc or a polyline's segment.".to_string()),
        }
    }

    /// The first pick: the object, or the first point with Points.
    fn take_pick(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if let Value::Option(id) = &value {
            if id == "points" && self.refs.is_empty() && !self.points {
                self.points = true;
                return Ok(Step::Next);
            }
            return Err("This step has no such option.".to_string());
        }
        if self.points {
            let r = Self::point(&value, cx)?;
            self.refs.push(r);
            if self.refs.len() == 2 {
                self.kind = Some(Kind::Aligned);
                if let Err(why) =
                    constraint::measure(cx.drafting, cx.space, Kind::Aligned, &self.refs)
                {
                    self.refs.pop();
                    return Err(why);
                }
            }
            return Ok(Step::Next);
        }
        let r = Self::curve(&value, cx, MEASURED_TYPES)?;
        let kind = Self::kind_of(&r, cx)?;
        constraint::measure(cx.drafting, cx.space, kind, std::slice::from_ref(&r))?;
        self.kind = Some(kind);
        self.refs.push(r);
        Ok(Step::Next)
    }

    /// A second line clicked at the placement step: the angle between
    /// the two lines, placed next.
    fn take_second_line(&mut self, value: &Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let r = Self::curve(value, cx, STRAIGHT_TYPES)?;
        if r == self.refs[0] {
            return Err(
                "Pick another line for an angle, or click where the dimension goes.".to_string(),
            );
        }
        if Self::kind_of(&r, cx)? != Kind::Aligned {
            return Err("An angle is measured between two lines: pick a line.".to_string());
        }
        let mut refs = self.refs.clone();
        refs.push(r);
        constraint::measure(cx.drafting, cx.space, Kind::Angular, &refs)?;
        self.kind = Some(Kind::Angular);
        self.refs = refs;
        Ok(Step::Next)
    }
}

impl Command for SketchDimensionCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if let Some(measured) = self.measured {
            let angle = self.kind.is_some_and(Kind::is_angle);
            return Request::new(Ask::Text, "Value or expression")
                .default(Value::Text(number_text(measured, angle)));
        }
        if self.picking() {
            return match (self.points, self.refs.len()) {
                (true, 0) => Request::new(Ask::Entity, "Select the first point"),
                (true, _) => Request::new(Ask::Entity, "Select the second point"),
                (false, 0) => {
                    Request::entity_of("Select a line, a circle or an arc", MEASURED_TYPES)
                        .option("points", "Points")
                }
                (false, _) => Request::entity_of("Select the second line", STRAIGHT_TYPES),
            };
        }
        if self.one_line() {
            // As the sketch's Dimension: a second line clicked gives the
            // angle between them.
            return Request::new(
                Ask::Point,
                "Click where the dimension goes, or select a second line for an angle",
            )
            .or_entity(STRAIGHT_TYPES);
        }
        Request::new(Ask::Point, "Click where the dimension goes")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.note = None;
        let Some(kind) = self.kind.filter(|_| !self.picking()) else {
            return self.take_pick(value, cx);
        };
        if self.measured.is_some() {
            let text = match value {
                Value::Text(text) => text,
                Value::Number(n) | Value::Distance(n) => number_text(n, false),
                _ => return Err("Type a value or an expression.".to_string()),
            };
            let new = NewConstraint {
                expression: Some(text),
                form: Form::Annotational,
                text_at: self.place,
                ..NewConstraint::new(kind, self.refs.clone())
            };
            constraint::add(cx.drafting, cx.space, new, cx.parameters)?;
            self.note = standing(cx.drafting, cx.space, &self.refs);
            return Ok(Step::Done);
        }
        match value {
            Value::Pick { .. } if self.one_line() => self.take_second_line(&value, cx),
            Value::Point(at) => {
                self.measured = Some(constraint::measure(
                    cx.drafting,
                    cx.space,
                    kind,
                    &self.refs,
                )?);
                self.place = Some(at);
                Ok(Step::Next)
            }
            _ => Err("Click where the dimension goes.".to_string()),
        }
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}
