// SPDX-License-Identifier: MIT
//! Edit Spline on the command line (mitcad#5220), in the established
//! steps: a spline selected (or selected before the command), then the
//! options as links until Exit or Enter:
//!
//! - **Close** or **Open** (as the spline is), **Join** (the objects
//!   meeting its ends, selected), **Fit data** (a spline with fit points),
//!   **Edit vertex**, **Method** (Fit or CV: the spline given fit points at
//!   its knots or its fit data purged, its shape kept), **Convert to
//!   polyline** (a precision, then the command ends), **Reverse**,
//!   **Undo** (the last edit of this command taken back) and **Exit**.
//! - **Fit data**: **Add** (a fit point picked, then new points after it,
//!   or **Before** it, until Enter), **Close** or **Open**, **Delete**
//!   (fit points picked until Enter), **Kink** (points on the spline
//!   until Enter), **Move** (the fit points one by one from the first:
//!   a new location, **Next**, **Previous**, **Select point**, **Exit**),
//!   **Purge**, **Tangents** (the start's direction, then the end's, or
//!   **System default** for an end free of bend; a closed spline's one),
//!   **Tolerance** and **Exit**.
//! - **Edit vertex**: **Add** (points on the spline until Enter),
//!   **Delete** (control points picked until Enter), **Elevate order**,
//!   **Move** (as the fit points'), **Weight** (a weight for each control
//!   point in turn, with Next, Previous, Select point and Exit) and
//!   **Exit**.
//!
//! The work is [`crate::spline_edit`]'s, so the command line and the JSON
//! command `drafting_edit_spline` do the same. The whole command is one
//! undo step, as every command of the line is; its Undo works inside it.

use mitcad_geom2d::geometry::P2;

use super::input::show_number;
use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Entity, EntityKind, Spline};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::spline_edit::{SplineEdit, edit_spline, nearest_control, nearest_fit, visible_control};
use crate::store::DrawPos;

/// The step the command is at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    /// The spline's options.
    #[default]
    Main,
    /// The objects to join.
    Join,
    /// Fit or CV.
    Method,
    /// Convert to polyline's precision.
    Precision,
    /// The fit data options.
    Fit,
    /// The fit point new points are added next to.
    FitAddAt,
    /// A new fit point.
    FitAddPoint,
    FitDelete,
    FitKink,
    /// A fit point's new location.
    FitMove,
    /// The fit point Move goes on with.
    FitSelect,
    StartTangent,
    EndTangent,
    Tolerance,
    /// The control point options.
    Vertex,
    VertexAdd,
    VertexDelete,
    /// A control point's new location.
    VertexMove,
    /// The control point Move goes on with.
    VertexSelect,
    /// A control point's weight.
    Weight,
    /// The control point Weight goes on with.
    WeightSelect,
    /// The new order.
    Order,
}

/// What an edit changed, for the command's Undo: the spline as it was
/// and the entities Join erased, in draw order, each with the entity it
/// lay on (None at the bottom).
struct Undone {
    spline: Entity,
    erased: Vec<(Entity, Option<Handle>)>,
}

/// Edit Spline.
#[derive(Default)]
pub struct SplineEditCommand {
    spline: Option<Handle>,
    stage: Stage,
    /// The fit or control point Move, Weight and Add work at.
    current: usize,
    /// Add: the next new point goes before the current fit point.
    before: bool,
    /// Tangents: the start's direction (None: free of bend), once given.
    start: Option<Option<P2>>,
    /// The edits made, the last last.
    undo: Vec<Undone>,
}

pub fn make_spline_edit() -> Box<dyn Command> {
    Box::<SplineEditCommand>::default()
}

const GONE: &str = "The spline is no longer in the drawing.";

/// The spline `h` of a space.
fn spline_of(d: &Drafting, space: &SpaceId, h: Handle) -> Option<Spline> {
    match &d.space(space)?.get(h)?.kind {
        EntityKind::Spline(s) => Some(s.clone()),
        _ => None,
    }
}

/// A direction of an angle (radians).
fn direction(angle: f64) -> P2 {
    [angle.cos(), angle.sin()]
}

/// A point's step through a spline's points: a new location, or Next,
/// Previous, Select point and Exit, Enter taking Next.
fn walk(prompt: &str, base: Option<P2>) -> Request {
    Request::new(Ask::Point, prompt)
        .option("next", "Next")
        .option("previous", "Previous")
        .option("select", "Select point")
        .option("exit", "Exit")
        .default(Value::Option("next".to_string()))
        .base(base)
}

/// A count of steps of `count` points round from `current`.
fn stepped(current: usize, count: usize, forward: bool) -> usize {
    if count == 0 {
        0
    } else if forward {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    }
}

impl SplineEditCommand {
    fn spline(&self, d: &Drafting, space: &SpaceId) -> Option<Spline> {
        spline_of(d, space, self.spline?)
    }

    /// Makes one edit, remembering what it changed for Undo.
    fn edit(&mut self, cx: &mut Context<'_>, edit: SplineEdit) -> Result<(), String> {
        let h = self.spline.ok_or(GONE)?;
        let store = cx
            .drafting
            .space(cx.space)
            .ok_or("The drawing has no such space.")?;
        let spline = store.get(h).map(|e| (**e).clone()).ok_or(GONE)?;
        let mut erased: Vec<(DrawPos, Entity, Option<Handle>)> = Vec::new();
        if let SplineEdit::Join(handles) = &edit {
            for o in handles {
                if *o == h || erased.iter().any(|(_, e, _)| e.handle == *o) {
                    continue;
                }
                if let (Some(e), Some(pos)) = (store.get(*o), store.position(*o)) {
                    let below = store.neighbours(*o).and_then(|n| n.0);
                    erased.push((pos, (**e).clone(), below));
                }
            }
            erased.sort_by_key(|(pos, ..)| *pos);
        }
        edit_spline(cx.drafting, cx.space, h, &edit)?;
        self.undo.push(Undone {
            spline,
            erased: erased.into_iter().map(|(_, e, below)| (e, below)).collect(),
        });
        Ok(())
    }

    /// Undo: the last edit of the command taken back.
    fn undo(&mut self, cx: &mut Context<'_>) -> Result<(), String> {
        let last = self
            .undo
            .pop()
            .ok_or("Nothing was edited in this command to undo.")?;
        let store = cx
            .drafting
            .space_mut(cx.space)
            .ok_or("The drawing has no such space.")?;
        if !store.replace(last.spline) {
            return Err(GONE.to_string());
        }
        for (e, below) in last.erased {
            let h = e.handle;
            store.push(e);
            match below {
                Some(b) => {
                    store.move_next_to(h, b, true);
                }
                None => {
                    store.send_to_back(h);
                }
            }
        }
        self.current = 0;
        Ok(())
    }

    /// The point a step works at keeps within the points there are.
    fn keep_current(&mut self, count: usize) {
        if self.current >= count {
            self.current = count.saturating_sub(1);
        }
    }

    fn main_request(s: &Spline) -> Request {
        let mut r = Request::new(Ask::Choice, "Spline option");
        r = if s.closed {
            r.option("open", "Open")
        } else {
            r.option("close", "Close")
        };
        r = r.option("join", "Join");
        if !s.fit.is_empty() {
            r = r.option("fit", "Fit data");
        }
        r.option("vertex", "Edit vertex")
            .option("method", "Method")
            .option("polyline", "Convert to polyline")
            .option("reverse", "Reverse")
            .option("undo", "Undo")
            .option("exit", "Exit")
            .default(Value::Option("exit".to_string()))
    }

    fn fit_request(s: &Spline) -> Request {
        let r = Request::new(Ask::Choice, "Fit data option").option("add", "Add");
        let r = if s.closed {
            r.option("open", "Open")
        } else {
            r.option("close", "Close")
        };
        r.option("delete", "Delete")
            .option("kink", "Kink")
            .option("move", "Move")
            .option("purge", "Purge")
            .option("tangents", "Tangents")
            .option("tolerance", "Tolerance")
            .option("exit", "Exit")
            .default(Value::Option("exit".to_string()))
    }

    fn vertex_request() -> Request {
        Request::new(Ask::Choice, "Vertex option")
            .option("add", "Add")
            .option("delete", "Delete")
            .option("elevate", "Elevate order")
            .option("move", "Move")
            .option("weight", "Weight")
            .option("exit", "Exit")
            .default(Value::Option("exit".to_string()))
    }

    /// The main options' values.
    fn take_main(
        &mut self,
        value: Value,
        cx: &mut Context<'_>,
        s: &Spline,
    ) -> Result<Step, String> {
        let id = match value {
            Value::Option(id) => id,
            Value::Enter => return Ok(Step::Done),
            _ => return Err("Choose one of the options.".to_string()),
        };
        match id.as_str() {
            "close" => self.edit(cx, SplineEdit::Close)?,
            "open" => self.edit(cx, SplineEdit::Open)?,
            "join" => self.stage = Stage::Join,
            "fit" => {
                if s.fit.is_empty() {
                    return Err(
                        "The spline has no fit points: edit its control points.".to_string()
                    );
                }
                self.stage = Stage::Fit;
            }
            "vertex" => self.stage = Stage::Vertex,
            "method" => self.stage = Stage::Method,
            "polyline" => self.stage = Stage::Precision,
            "reverse" => self.edit(cx, SplineEdit::Reverse)?,
            "undo" => self.undo(cx)?,
            "exit" => return Ok(Step::Done),
            _ => return Err("Choose one of the options.".to_string()),
        }
        Ok(Step::Next)
    }

    /// The fit data options' values.
    fn take_fit(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let id = match value {
            Value::Option(id) => id,
            Value::Enter => {
                self.stage = Stage::Main;
                return Ok(Step::Next);
            }
            _ => return Err("Choose one of the options.".to_string()),
        };
        self.current = 0;
        match id.as_str() {
            "add" => self.stage = Stage::FitAddAt,
            "close" => self.edit(cx, SplineEdit::Close)?,
            "open" => self.edit(cx, SplineEdit::Open)?,
            "delete" => self.stage = Stage::FitDelete,
            "kink" => self.stage = Stage::FitKink,
            "move" => self.stage = Stage::FitMove,
            "purge" => {
                self.edit(cx, SplineEdit::PurgeFit)?;
                self.stage = Stage::Main;
            }
            "tangents" => {
                self.start = None;
                self.stage = Stage::StartTangent;
            }
            "tolerance" => self.stage = Stage::Tolerance,
            "exit" => self.stage = Stage::Main,
            _ => return Err("Choose one of the options.".to_string()),
        }
        Ok(Step::Next)
    }

    /// The vertex options' values.
    fn take_vertex(&mut self, value: Value) -> Result<Step, String> {
        let id = match value {
            Value::Option(id) => id,
            Value::Enter => {
                self.stage = Stage::Main;
                return Ok(Step::Next);
            }
            _ => return Err("Choose one of the options.".to_string()),
        };
        self.current = 0;
        self.stage = match id.as_str() {
            "add" => Stage::VertexAdd,
            "delete" => Stage::VertexDelete,
            "elevate" => Stage::Order,
            "move" => Stage::VertexMove,
            "weight" => Stage::Weight,
            "exit" => Stage::Main,
            _ => return Err("Choose one of the options.".to_string()),
        };
        Ok(Step::Next)
    }

    /// Takes a Move or Weight step's Next, Previous, Select point or Exit
    /// (Enter: Next); false for another value.
    fn walk_option(&mut self, value: &Value, count: usize, select: Stage, exit: Stage) -> bool {
        let id = match value {
            Value::Option(id) => id.as_str(),
            Value::Enter => "next",
            _ => return false,
        };
        match id {
            "next" => self.current = stepped(self.current, count, true),
            "previous" => self.current = stepped(self.current, count, false),
            "select" => self.stage = select,
            "exit" => self.stage = exit,
            _ => return false,
        }
        true
    }
}

impl Command for SplineEditCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let Some(s) = self.spline(drafting, space) else {
            return Request::new(Ask::Selection, "Select a spline");
        };
        let fit_at = |i: usize| s.fit.get(i).copied();
        let control_at = |i: usize| s.control.get(i).copied();
        match self.stage {
            Stage::Main => Self::main_request(&s),
            Stage::Join => Request::new(Ask::Selection, "Select the objects to join to the spline"),
            Stage::Method => Request::new(Ask::Choice, "Spline method")
                .option("fit", "Fit")
                .option("cv", "CV")
                .default(Value::Option(
                    if s.fit.is_empty() { "cv" } else { "fit" }.to_string(),
                )),
            Stage::Precision => {
                Request::new(Ask::Number, "Precision (0 to 99)").default(Value::Number(10.0))
            }
            Stage::Fit => Self::fit_request(&s),
            Stage::FitAddAt => Request::new(Ask::Point, "Fit point to add next to"),
            Stage::FitAddPoint => {
                let r = Request::new(Ask::Point, "New fit point").base(fit_at(self.current));
                if self.before {
                    r.option("after", "After")
                } else {
                    r.option("before", "Before")
                }
            }
            Stage::FitDelete => Request::new(Ask::Point, "Fit point to delete"),
            Stage::FitKink => Request::new(Ask::Point, "Point on the spline"),
            Stage::FitMove => walk("New location of the fit point", fit_at(self.current)),
            Stage::FitSelect | Stage::VertexSelect | Stage::WeightSelect => {
                Request::new(Ask::Point, "Point to go on with")
            }
            Stage::StartTangent => {
                let prompt = if s.closed { "Tangent" } else { "Start tangent" };
                Request::new(Ask::Angle, prompt)
                    .option("default", "System default")
                    .default(Value::Option("default".to_string()))
                    .base(fit_at(0))
            }
            Stage::EndTangent => Request::new(Ask::Angle, "End tangent")
                .option("default", "System default")
                .default(Value::Option("default".to_string()))
                .base(s.fit.last().copied()),
            Stage::Tolerance => Request::new(Ask::Distance, "Fit tolerance")
                .default(Value::Distance(s.fit_tolerance)),
            Stage::Vertex => Self::vertex_request(),
            Stage::VertexAdd => Request::new(Ask::Point, "Point on the spline"),
            Stage::VertexDelete => Request::new(Ask::Point, "Control point to delete"),
            Stage::VertexMove => walk(
                "New location of the control point",
                control_at(self.current),
            ),
            Stage::Weight => {
                let now = s.weights.get(self.current).copied().unwrap_or(1.0);
                let prompt = format!("New weight (now {})", show_number(now));
                let mut r = walk(&prompt, None);
                r.ask = Ask::Number;
                r
            }
            Stage::Order => Request::new(Ask::Number, "New order")
                .default(Value::Number(f64::from(s.degree + 2))),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(h) = self.spline else {
            let handles = selected(value, cx.drafting, cx.space, |_| None)?;
            let [h] = handles.as_slice() else {
                return Err("Select one spline.".to_string());
            };
            if spline_of(cx.drafting, cx.space, *h).is_none() {
                return Err("Select a spline.".to_string());
            }
            self.spline = Some(*h);
            return Ok(Step::Next);
        };
        let s = spline_of(cx.drafting, cx.space, h).ok_or(GONE)?;
        let fits = s.fit.len();
        let shown = visible_control(&s);
        match self.stage {
            Stage::Main => return self.take_main(value, cx, &s),
            Stage::Join => {
                // Enter with nothing selected joins nothing.
                let nothing = match &value {
                    Value::Enter => true,
                    Value::Selection(v) => v.is_empty(),
                    _ => false,
                };
                if !nothing {
                    let others = selected(value, cx.drafting, cx.space, |_| None)?;
                    self.edit(cx, SplineEdit::Join(others))?;
                }
                self.stage = Stage::Main;
            }
            Stage::Method => {
                let id = match value {
                    Value::Option(id) => id,
                    _ => return Err("Choose Fit or CV.".to_string()),
                };
                match (id.as_str(), s.fit.is_empty()) {
                    ("fit", true) => self.edit(cx, SplineEdit::ToFit)?,
                    ("cv", false) => self.edit(cx, SplineEdit::PurgeFit)?,
                    ("fit" | "cv", _) => {}
                    _ => return Err("Choose Fit or CV.".to_string()),
                }
                self.stage = Stage::Main;
            }
            Stage::Precision => {
                let Value::Number(p) = value else {
                    return Err("Type a precision from 0 to 99.".to_string());
                };
                if !(p.is_finite() && (0.0..=99.0).contains(&p) && p.fract() == 0.0) {
                    return Err("Type a precision from 0 to 99.".to_string());
                }
                self.edit(
                    cx,
                    SplineEdit::ToPolyline {
                        precision: p as u32,
                    },
                )?;
                return Ok(Step::Done);
            }
            Stage::Fit => return self.take_fit(value, cx),
            Stage::FitAddAt => match value {
                Value::Point(p) => {
                    self.current = nearest_fit(&s, p).ok_or("The spline has no fit points.")?;
                    self.before = false;
                    self.stage = Stage::FitAddPoint;
                }
                Value::Enter => self.stage = Stage::Fit,
                _ => return Err("Pick a fit point.".to_string()),
            },
            Stage::FitAddPoint => match value {
                Value::Point(at) => {
                    let (index, before) = (self.current, self.before);
                    self.edit(cx, SplineEdit::AddFit { index, before, at })?;
                    // The next new point goes after this one.
                    self.current = if before { index } else { index + 1 };
                    self.before = false;
                }
                Value::Option(id) if id == "before" || id == "after" => {
                    self.before = id == "before";
                }
                Value::Enter => self.stage = Stage::FitAddAt,
                _ => return Err("Give the new fit point.".to_string()),
            },
            Stage::FitDelete => match value {
                Value::Point(p) => {
                    let index = nearest_fit(&s, p).ok_or("The spline has no fit points.")?;
                    self.edit(cx, SplineEdit::DeleteFit { index })?;
                }
                Value::Enter => self.stage = Stage::Fit,
                _ => return Err("Pick a fit point.".to_string()),
            },
            Stage::FitKink => match value {
                Value::Point(at) => self.edit(cx, SplineEdit::Kink { at })?,
                Value::Enter => self.stage = Stage::Fit,
                _ => return Err("Give a point on the spline.".to_string()),
            },
            Stage::FitMove => {
                self.keep_current(fits);
                if let Value::Point(to) = value {
                    let index = self.current;
                    self.edit(cx, SplineEdit::MoveFit { index, to })?;
                } else if !self.walk_option(&value, fits, Stage::FitSelect, Stage::Fit) {
                    return Err("Give the new location, or choose an option.".to_string());
                }
            }
            Stage::FitSelect | Stage::VertexSelect | Stage::WeightSelect => {
                let Value::Point(p) = value else {
                    return Err("Pick the point to go on with.".to_string());
                };
                let (found, next) = match self.stage {
                    Stage::FitSelect => (nearest_fit(&s, p), Stage::FitMove),
                    Stage::VertexSelect => (nearest_control(&s, p), Stage::VertexMove),
                    _ => (nearest_control(&s, p), Stage::Weight),
                };
                self.current = found.ok_or("The spline has no such points.")?;
                self.stage = next;
            }
            Stage::StartTangent | Stage::EndTangent => {
                let t = match value {
                    Value::Angle(a) => Some(direction(a)),
                    Value::Option(id) if id == "default" => None,
                    Value::Enter => None,
                    _ => return Err("Give the direction, or choose System default.".to_string()),
                };
                match (self.stage, s.closed) {
                    (Stage::StartTangent, true) => {
                        self.edit(cx, SplineEdit::Tangents { start: t, end: t })?;
                        self.stage = Stage::Fit;
                    }
                    (Stage::StartTangent, false) => {
                        self.start = Some(t);
                        self.stage = Stage::EndTangent;
                    }
                    _ => {
                        let start = self.start.take().flatten();
                        self.edit(cx, SplineEdit::Tangents { start, end: t })?;
                        self.stage = Stage::Fit;
                    }
                }
            }
            Stage::Tolerance => {
                let tolerance = match value {
                    Value::Distance(d) | Value::Number(d) => d,
                    _ => return Err("Type the fit tolerance.".to_string()),
                };
                self.edit(cx, SplineEdit::Tolerance(tolerance))?;
                self.stage = Stage::Fit;
            }
            Stage::Vertex => return self.take_vertex(value),
            Stage::VertexAdd => match value {
                Value::Point(at) => self.edit(cx, SplineEdit::AddControl { at })?,
                Value::Enter => self.stage = Stage::Vertex,
                _ => return Err("Give a point on the spline.".to_string()),
            },
            Stage::VertexDelete => match value {
                Value::Point(p) => {
                    let index =
                        nearest_control(&s, p).ok_or("The spline has no control points.")?;
                    self.edit(cx, SplineEdit::DeleteControl { index })?;
                }
                Value::Enter => self.stage = Stage::Vertex,
                _ => return Err("Pick a control point.".to_string()),
            },
            Stage::VertexMove => {
                self.keep_current(shown);
                if let Value::Point(to) = value {
                    let index = self.current;
                    self.edit(cx, SplineEdit::MoveControl { index, to })?;
                } else if !self.walk_option(&value, shown, Stage::VertexSelect, Stage::Vertex) {
                    return Err("Give the new location, or choose an option.".to_string());
                }
            }
            Stage::Weight => {
                self.keep_current(shown);
                if let Value::Number(weight) = value {
                    let index = self.current;
                    self.edit(cx, SplineEdit::Weight { index, weight })?;
                } else if !self.walk_option(&value, shown, Stage::WeightSelect, Stage::Vertex) {
                    return Err("Type the new weight, or choose an option.".to_string());
                }
            }
            Stage::Order => {
                let Value::Number(order) = value else {
                    return Err("Type the new order.".to_string());
                };
                if !(order.is_finite() && order >= 1.0 && order.fract() == 0.0) {
                    return Err("An order is a whole number.".to_string());
                }
                self.edit(cx, SplineEdit::ElevateOrder(order as u32))?;
                self.stage = Stage::Vertex;
            }
        }
        Ok(Step::Next)
    }
}
