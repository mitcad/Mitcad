// SPDX-License-Identifier: MIT
//! Measure, Distance, Area and List (mitcad#4750): the inquiry commands.
//! Each reports through [`Command::report`] what [`crate::inquiry`]
//! works out, in the drawing's units and formats; none changes the
//! drawing.
//!
//! - Measure: Distance (two points), Radius (an arc or a circle), Angle
//!   (an arc, two lines, or a vertex and two points) and Area (corners, or
//!   the Object option for an entity's), switched by its options; it goes
//!   on measuring until Esc, or Enter at its first prompt.
//! - Distance: Measure's distance, once.
//! - Area: Measure's area, once.
//! - List: each selected entity's kind, layer, properties and values.

use std::f64::consts::TAU;

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::inquiry::{self, Report};
use crate::space::{Drafting, SpaceId};

pub(super) fn make_measure() -> Box<dyn Command> {
    Box::new(Measure::new(Mode::Distance, true))
}

pub(super) fn make_distance() -> Box<dyn Command> {
    Box::new(Measure::new(Mode::Distance, false))
}

pub(super) fn make_area() -> Box<dyn Command> {
    Box::new(Measure::new(Mode::Area, false))
}

pub(super) fn make_list() -> Box<dyn Command> {
    Box::new(List::default())
}

/// What Measure measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Distance,
    Radius,
    Angle,
    Area,
}

/// Where a measure is.
#[derive(Clone, Debug, PartialEq)]
enum Stage {
    /// Its first prompt: the first point, the arc or circle, the arc or
    /// first line, the first corner.
    Start,
    /// The distance's second point, from the first.
    Second(P2),
    /// The angle's second line, the first given.
    SecondLine((P2, P2)),
    /// The angle's vertex.
    Vertex,
    /// The angle's first end, from the vertex.
    FirstEnd(P2),
    /// The angle's second end: the vertex and the first end.
    SecondEnd(P2, P2),
    /// The area's next corner, the corners so far given.
    Corners(Vec<P2>),
    /// The area's entity.
    Object,
}

struct Measure {
    mode: Mode,
    /// Measure goes on after each measurement and switches modes by its
    /// options; Distance and Area end after one.
    repeat: bool,
    stage: Stage,
    report: Option<Report>,
}

impl Measure {
    fn new(mode: Mode, repeat: bool) -> Measure {
        Measure {
            mode,
            repeat,
            stage: Stage::Start,
            report: None,
        }
    }

    /// The step after a measurement: Measure's first prompt again, or the
    /// end.
    fn measured(&mut self, report: Report) -> Step {
        self.report = Some(report);
        self.stage = Stage::Start;
        if self.repeat { Step::Next } else { Step::Done }
    }

    /// Measure's modes as options of its first prompts.
    fn modes(&self, request: Request) -> Request {
        if !self.repeat {
            return request;
        }
        request
            .option("distance", "Distance")
            .option("radius", "Radius")
            .option("angle", "Angle")
            .option("area", "Area")
    }
}

/// The selected entity of a selection: the first one in the space.
fn selected<'a>(cx: &'a Context<'_>, handles: &[Handle]) -> Option<&'a Entity> {
    let space = cx.drafting.space(cx.space)?;
    handles
        .iter()
        .find_map(|h| space.get(*h))
        .map(|e| e.as_ref())
}

impl Command for Measure {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match (&self.stage, self.mode) {
            (Stage::Start, Mode::Distance) => {
                self.modes(Request::new(Ask::Point, "First point").default(Value::Enter))
            }
            (Stage::Start, Mode::Radius) => self.modes(
                Request::new(Ask::Selection, "Select an arc or a circle").default(Value::Enter),
            ),
            (Stage::Start, Mode::Angle) => self.modes(
                Request::new(
                    Ask::Selection,
                    "Select an arc or a line, or Enter to give a vertex",
                )
                .default(Value::Enter),
            ),
            (Stage::Start, Mode::Area) => self.modes(
                Request::new(Ask::Point, "First corner")
                    .option("object", "Object")
                    .default(Value::Enter),
            ),
            (Stage::Second(first), _) => {
                Request::new(Ask::Point, "Second point").base(Some(*first))
            }
            (Stage::SecondLine(_), _) => Request::new(Ask::Selection, "Select the second line"),
            (Stage::Vertex, _) => Request::new(Ask::Point, "Vertex of the angle"),
            (Stage::FirstEnd(vertex), _) => {
                Request::new(Ask::Point, "First end of the angle").base(Some(*vertex))
            }
            (Stage::SecondEnd(vertex, _), _) => {
                Request::new(Ask::Point, "Second end of the angle").base(Some(*vertex))
            }
            (Stage::Corners(corners), _) => Request::new(Ask::Point, "Next corner")
                .base(corners.last().copied())
                .default(Value::Enter),
            (Stage::Object, _) => Request::new(
                Ask::Selection,
                "Select a circle, an ellipse, a polyline, a spline, a hatch or a region",
            ),
        }
    }

    /// A refused value leaves the stage as it was; the command line then
    /// starts the command again from its values anyway.
    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let units = *cx.drafting.units();
        // A report is the step's that measured, not a later one's.
        self.report = None;
        if let Value::Option(id) = &value {
            match id.as_str() {
                "object" => self.stage = Stage::Object,
                "distance" => self.mode = Mode::Distance,
                "radius" => self.mode = Mode::Radius,
                "angle" => self.mode = Mode::Angle,
                "area" => self.mode = Mode::Area,
                _ => return Err("This step has no such option.".to_string()),
            }
            if id != "object" {
                self.stage = Stage::Start;
            }
            return Ok(Step::Next);
        }
        let stage = std::mem::replace(&mut self.stage, Stage::Start);
        match (stage, value) {
            // Enter at a first prompt ends.
            (Stage::Start, Value::Enter) if self.mode != Mode::Angle => Ok(Step::Done),
            (Stage::Start, Value::Enter) => {
                self.stage = Stage::Vertex;
                Ok(Step::Next)
            }
            (Stage::Start, Value::Point(p)) => {
                self.stage = match self.mode {
                    Mode::Area => Stage::Corners(vec![p]),
                    _ => Stage::Second(p),
                };
                Ok(Step::Next)
            }
            (Stage::Second(a), Value::Point(b)) => {
                Ok(self.measured(inquiry::distance_report(a, b, &units)))
            }
            (Stage::Start, Value::Selection(handles)) if self.mode == Mode::Radius => {
                let entity = selected(cx, &handles)
                    .ok_or_else(|| "Select an arc or a circle.".to_string())?;
                let radius = inquiry::radius_of(entity)?;
                Ok(self.measured(inquiry::radius_report(radius, &units)))
            }
            (Stage::Start, Value::Selection(handles)) if self.mode == Mode::Angle => {
                let Some(entity) = selected(cx, &handles) else {
                    return Err("Select an arc or a line.".to_string());
                };
                if let EntityKind::Arc(a) = &entity.kind {
                    let sweep = (a.end_angle - a.start_angle).rem_euclid(TAU);
                    return Ok(self.measured(inquiry::angle_report(sweep, &units)));
                }
                let line =
                    inquiry::line_of(entity).map_err(|_| "Select an arc or a line.".to_string())?;
                self.stage = Stage::SecondLine(line);
                Ok(Step::Next)
            }
            (Stage::SecondLine(first), Value::Selection(handles)) => {
                self.stage = Stage::SecondLine(first);
                let entity = selected(cx, &handles).ok_or_else(|| "Select a line.".to_string())?;
                let second = inquiry::line_of(entity)?;
                let angle = inquiry::angle_between(first, second)?;
                Ok(self.measured(inquiry::angle_report(angle, &units)))
            }
            (Stage::Vertex, Value::Point(v)) => {
                self.stage = Stage::FirstEnd(v);
                Ok(Step::Next)
            }
            (Stage::FirstEnd(v), Value::Point(a)) => {
                self.stage = Stage::SecondEnd(v, a);
                Ok(Step::Next)
            }
            (Stage::SecondEnd(v, a), Value::Point(b)) => {
                self.stage = Stage::SecondEnd(v, a);
                let angle = inquiry::angle_at(v, a, b)?;
                Ok(self.measured(inquiry::angle_report(angle, &units)))
            }
            (Stage::Corners(mut corners), Value::Point(p)) => {
                corners.push(p);
                self.stage = Stage::Corners(corners);
                Ok(Step::Next)
            }
            (Stage::Corners(corners), Value::Enter) => {
                let enclosed = inquiry::points_area(&corners);
                self.stage = Stage::Corners(corners);
                Ok(self.measured(inquiry::area_report(enclosed?, &units)))
            }
            (Stage::Object, Value::Selection(handles)) => {
                self.stage = Stage::Object;
                let entity = selected(cx, &handles)
                    .ok_or_else(|| "Select an entity that encloses an area.".to_string())?;
                let enclosed = inquiry::entity_area(entity)?;
                Ok(self.measured(inquiry::area_report(enclosed, &units)))
            }
            (stage, _) => {
                self.stage = stage;
                Err("This step does not take that value.".to_string())
            }
        }
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }
}

/// List: the entities selected.
#[derive(Default)]
struct List {
    report: Option<Report>,
}

impl Command for List {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Select the entities to list")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handles = super::select::selected(value, cx.drafting, cx.space, |_| None)?;
        let space = cx
            .drafting
            .space(cx.space)
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        let entities = handles
            .iter()
            .filter_map(|h| space.get(*h))
            .map(|e| e.as_ref());
        self.report = Some(inquiry::list_report(
            entities,
            &cx.drafting.tables,
            cx.drafting.units(),
        ));
        Ok(Step::Done)
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }
}

#[cfg(test)]
#[path = "inquiry_cmds/tests.rs"]
mod tests;
