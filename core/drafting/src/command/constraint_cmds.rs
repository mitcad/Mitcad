// SPDX-License-Identifier: MIT
//! The constraint commands (mitcad#4753), on [`crate::constraint`]:
//!
//! - **Geometric Constraint** (`geometric_constraint`, `GCON`): the kind
//!   (Coincident, Collinear, Concentric, Fix, Parallel, Perpendicular,
//!   Horizontal, Vertical, Tangent, Symmetric, Equal), then the objects
//!   picked. A pick for a point takes the object's point nearest to where
//!   it was picked (an end, a middle, a center, a vertex); a pick for a
//!   curve takes the object (a polyline's segment nearest to the pick).
//!   Coincident takes two points, or a point and an object (Object);
//!   Fix a point, or an object (Object); Horizontal and Vertical a line,
//!   or two points (Points); Symmetric two objects, or two points
//!   (Points), and then the symmetry line.
//! - **Dimensional Constraint** (`dimensional_constraint`, `DCON`): the
//!   kind (Aligned, Horizontal, Vertical: two points, or a line with
//!   Object; Angular: two lines, or an arc; Radius, Diameter: a circle or
//!   an arc), then its value or an expression of the design's parameters
//!   and the drawing's other dimensional constraints, its value as drawn
//!   by Enter. Convert turns the associative dimensions selected into
//!   dimensional constraints.
//! - **Delete Constraints** (`delete_constraints`, `DELCON`): the
//!   constraints on the objects selected go.
//! - **Constraint Bar** (`constraint_bar`, `CBAR`): Show all or Hide all
//!   of the geometric constraints' symbols. **Dynamic Constraint Display**
//!   (`dynamic_constraint_display`, `DCDISPLAY`): Show or Hide the dynamic
//!   dimensional constraints. Both transparent settings of the drawing,
//!   saved with it ([`crate::constraint::marks::ConstraintDisplay`]).
//!
//! After a constraint is added the command line says how its group stands
//! (the sketch's solve states); a constraint that cannot hold with the
//! others, or that they hold already, is refused and the pick asked
//! again.

use super::pick::picked;
use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::constraint::build::{is_arc_part, nearest_curve_part, nearest_point_part};
use crate::constraint::expression::number_text;
use crate::constraint::{self, Kind, NewConstraint, Part, Ref};
use crate::entity::EntityKind;
use crate::space::{Drafting, SpaceId};

/// What a pick takes of the object picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// Its point nearest to the pick.
    Point,
    /// The object itself (a polyline's segment).
    Curve,
    /// The whole object, to fix it.
    Whole,
}

/// The part of the object picked a pick wants; refused in words when the
/// object has none.
fn part_of(value: &Value, cx: &Context<'_>, want: Want) -> Result<Option<Ref>, String> {
    let Some(pick) = picked(value, cx.drafting, cx.space)? else {
        return Ok(None);
    };
    let kind = &cx
        .drafting
        .space(cx.space)
        .and_then(|s| s.get(pick.handle))
        .ok_or("The picked object is not in this space.")?
        .kind;
    let part = match want {
        Want::Point => nearest_point_part(kind, pick.at)
            .ok_or("This object has no point to constrain: pick another.")?,
        Want::Curve => nearest_curve_part(kind, pick.at)
            .ok_or("Pick a line, a circle, an arc, an ellipse or a polyline's segment.")?,
        Want::Whole => {
            if crate::constraint::build::has_part(kind, Part::Whole) {
                Part::Whole
            } else {
                return Err("This object cannot take constraints: pick another.".to_string());
            }
        }
    };
    Ok(Some(Ref::new(pick.handle, part)))
}

/// What the group of a constraint added says: fully constrained or its
/// degrees of freedom, as the sketch says them.
pub(super) fn standing(drafting: &Drafting, space: &SpaceId, of: &[Ref]) -> Option<String> {
    let seeds: Vec<_> = of.iter().map(|r| r.entity).collect();
    let status = constraint::status(drafting, space, Some(seeds.as_slice()));
    let group = status.first()?;
    Some(match group.dof {
        0 => "Fully constrained.".to_string(),
        1 => "1 degree of freedom.".to_string(),
        n => format!("{n} degrees of freedom."),
    })
}

// --- Geometric Constraint -------------------------------------------------------

const GEOMETRIC: [Kind; 11] = [
    Kind::Coincident,
    Kind::Collinear,
    Kind::Concentric,
    Kind::Fix,
    Kind::Parallel,
    Kind::Perpendicular,
    Kind::Horizontal,
    Kind::Vertical,
    Kind::Tangent,
    Kind::Symmetric,
    Kind::Equal,
];

/// The command `geometric_constraint`.
#[derive(Default)]
pub struct GeometricConstraintCommand {
    kind: Option<Kind>,
    /// The other way of picking (Object, Points) was chosen.
    other: bool,
    refs: Vec<Ref>,
    note: Option<String>,
}

pub fn make_geometric_constraint() -> Box<dyn Command> {
    Box::<GeometricConstraintCommand>::default()
}

impl GeometricConstraintCommand {
    /// What each pick of the kind takes, in the way chosen.
    fn wants(&self) -> Vec<Want> {
        use Want::{Curve, Point, Whole};
        match (self.kind, self.other) {
            (Some(Kind::Coincident), false) => vec![Point, Point],
            (Some(Kind::Coincident), true) => vec![Point, Curve],
            (Some(Kind::Fix), false) => vec![Point],
            (Some(Kind::Fix), true) => vec![Whole],
            (Some(Kind::Horizontal | Kind::Vertical), false) => vec![Curve],
            (Some(Kind::Horizontal | Kind::Vertical), true) => vec![Point, Point],
            (Some(Kind::Symmetric), false) => vec![Curve, Curve, Curve],
            (Some(Kind::Symmetric), true) => vec![Point, Point, Curve],
            _ => vec![Curve, Curve],
        }
    }

    /// The option that changes the way of picking at this pick, if any:
    /// (id, name).
    fn switch(&self) -> Option<(&'static str, &'static str)> {
        if self.other {
            return None;
        }
        match (self.kind?, self.refs.len()) {
            (Kind::Coincident, 1) | (Kind::Fix, 0) => Some(("object", "Object")),
            (Kind::Horizontal | Kind::Vertical | Kind::Symmetric, 0) => Some(("points", "Points")),
            _ => None,
        }
    }
}

impl Command for GeometricConstraintCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        let Some(kind) = self.kind else {
            let mut request = Request::new(Ask::Choice, "Constraint");
            for k in GEOMETRIC {
                request = request.option(k.id(), k.name());
            }
            return request;
        };
        let wants = self.wants();
        let i = self.refs.len();
        let want = wants.get(i).copied().unwrap_or(Want::Curve);
        let prompt = if kind == Kind::Symmetric && i == 2 {
            "Select the symmetry line"
        } else {
            match (want, wants.len(), i) {
                (Want::Point, 1, _) => "Select the point",
                (Want::Point, _, 0) => "Select the first point",
                (Want::Point, _, _) => "Select the second point",
                (_, 1, _) => "Select the object",
                (_, _, 0) => "Select the first object",
                _ => "Select the second object",
            }
        };
        let request = Request::new(Ask::Entity, prompt);
        match self.switch() {
            Some((id, name)) => request.option(id, name),
            None => request,
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.note = None;
        let Some(kind) = self.kind else {
            let Value::Option(id) = value else {
                return Err("Choose a kind of constraint.".to_string());
            };
            self.kind = Some(
                Kind::of_id(&id)
                    .filter(|k| !k.is_dimensional())
                    .ok_or("Choose a kind of constraint.")?,
            );
            return Ok(Step::Next);
        };
        if let Value::Option(id) = &value {
            return match self.switch() {
                Some((switch, _)) if id.as_str() == switch => {
                    self.other = true;
                    Ok(Step::Next)
                }
                _ => Err("This step has no such option.".to_string()),
            };
        }
        let wants = self.wants();
        let want = wants[self.refs.len()];
        let Some(part) = part_of(&value, cx, want)? else {
            return Err("Pick an object.".to_string());
        };
        self.refs.push(part);
        if self.refs.len() < wants.len() {
            return Ok(Step::Next);
        }
        let new = NewConstraint::new(kind, self.refs.clone());
        match constraint::add(cx.drafting, cx.space, new, cx.parameters) {
            Ok(_) => {
                self.note = standing(cx.drafting, cx.space, &self.refs);
                Ok(Step::Done)
            }
            Err(why) => {
                self.refs.pop();
                Err(why)
            }
        }
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Dimensional Constraint -------------------------------------------------------

const DIMENSIONAL: [Kind; 6] = [
    Kind::Aligned,
    Kind::HorizontalDistance,
    Kind::VerticalDistance,
    Kind::Angular,
    Kind::Radius,
    Kind::Diameter,
];

/// The command `dimensional_constraint`.
#[derive(Default)]
pub struct DimensionalConstraintCommand {
    kind: Option<Kind>,
    /// Convert was chosen: the dimensions are asked.
    convert: bool,
    /// A line picked as itself (Object) for a distance.
    object: bool,
    refs: Vec<Ref>,
    /// The picks are done: the value is asked, its default the value as
    /// drawn.
    measured: Option<f64>,
    note: Option<String>,
}

pub fn make_dimensional_constraint() -> Box<dyn Command> {
    Box::<DimensionalConstraintCommand>::default()
}

impl DimensionalConstraintCommand {
    /// How many picks the kind takes, the first one given.
    fn picks(&self, drafting: &Drafting, space: &SpaceId) -> usize {
        match self.kind {
            Some(Kind::Radius | Kind::Diameter) => 1,
            Some(Kind::Angular) => {
                let arc = self.refs.first().is_some_and(|r| {
                    drafting
                        .space(space)
                        .and_then(|s| s.get(r.entity))
                        .is_some_and(|e| is_arc_part(&e.kind, r.part))
                });
                if arc { 1 } else { 2 }
            }
            _ if self.object => 1,
            _ => 2,
        }
    }

    fn want(&self) -> Want {
        match self.kind {
            Some(Kind::Aligned | Kind::HorizontalDistance | Kind::VerticalDistance)
                if !self.object =>
            {
                Want::Point
            }
            _ => Want::Curve,
        }
    }
}

impl Command for DimensionalConstraintCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.convert {
            return Request::new(
                Ask::Selection,
                "Select the associative dimensions to convert",
            );
        }
        let Some(kind) = self.kind else {
            let mut request = Request::new(Ask::Choice, "Dimensional constraint");
            for k in DIMENSIONAL {
                request = request.option(k.id(), k.name());
            }
            return request.option("convert", "Convert");
        };
        if let Some(measured) = self.measured {
            return Request::new(Ask::Text, "Value or expression")
                .default(Value::Text(number_text(measured, kind.is_angle())));
        }
        let i = self.refs.len();
        match (kind, self.want()) {
            (Kind::Radius | Kind::Diameter, _) => {
                Request::new(Ask::Entity, "Select a circle or an arc")
            }
            (Kind::Angular, _) if i == 0 => {
                Request::new(Ask::Entity, "Select the first line or an arc")
            }
            (Kind::Angular, _) => Request::new(Ask::Entity, "Select the second line"),
            (_, Want::Point) if i == 0 => {
                Request::new(Ask::Entity, "Select the first point").option("object", "Object")
            }
            (_, Want::Point) => Request::new(Ask::Entity, "Select the second point"),
            _ => Request::new(Ask::Entity, "Select the line"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.note = None;
        if self.convert {
            return self.convert_selected(value, cx);
        }
        let Some(kind) = self.kind else {
            let Value::Option(id) = value else {
                return Err("Choose a kind of dimensional constraint.".to_string());
            };
            if id == "convert" {
                self.convert = true;
                return Ok(Step::Next);
            }
            self.kind = Some(
                Kind::of_id(&id)
                    .filter(|k| k.is_dimensional())
                    .ok_or("Choose a kind of dimensional constraint.")?,
            );
            return Ok(Step::Next);
        };
        if self.measured.is_some() {
            let text = match value {
                Value::Text(text) => text,
                Value::Number(n) | Value::Distance(n) => number_text(n, false),
                _ => return Err("Type a value or an expression.".to_string()),
            };
            let new = NewConstraint {
                expression: Some(text),
                ..NewConstraint::new(kind, self.refs.clone())
            };
            constraint::add(cx.drafting, cx.space, new, cx.parameters)?;
            self.note = standing(cx.drafting, cx.space, &self.refs);
            return Ok(Step::Done);
        }
        if let Value::Option(id) = &value {
            if id == "object" && self.refs.is_empty() && self.want() == Want::Point {
                self.object = true;
                return Ok(Step::Next);
            }
            return Err("This step has no such option.".to_string());
        }
        let Some(part) = part_of(&value, cx, self.want())? else {
            return Err("Pick an object.".to_string());
        };
        self.refs.push(part);
        if self.refs.len() < self.picks(cx.drafting, cx.space) {
            return Ok(Step::Next);
        }
        match constraint::measure(cx.drafting, cx.space, kind, &self.refs) {
            Ok(value) => {
                self.measured = Some(value);
                Ok(Step::Next)
            }
            Err(why) => {
                self.refs.pop();
                Err(why)
            }
        }
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

impl DimensionalConstraintCommand {
    /// Convert: each associative dimension selected becomes an
    /// annotational dimensional constraint.
    fn convert_selected(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handles = selected(value, cx.drafting, cx.space, |kind| match kind {
            EntityKind::Dimension(_) => None,
            _ => Some("Only dimensions convert"),
        })?;
        let mut converted = 0;
        let mut refused = 0;
        for h in handles {
            match constraint::from_dimension(cx.drafting, cx.space, h, cx.parameters) {
                Ok(_) => converted += 1,
                Err(_) => refused += 1,
            }
        }
        if converted == 0 {
            return Err(
                "None of the dimensions is tied to what it measures in a way a constraint \
                 holds: select others."
                    .to_string(),
            );
        }
        let done = match converted {
            1 => "1 dimension converted.".to_string(),
            n => format!("{n} dimensions converted."),
        };
        self.note = Some(match refused {
            0 => done,
            1 => format!("{done} 1 could not be converted."),
            n => format!("{done} {n} could not be converted."),
        });
        Ok(Step::Done)
    }
}

// --- Delete Constraints -----------------------------------------------------------

/// The command `delete_constraints`.
#[derive(Default)]
pub struct DeleteConstraintsCommand {
    note: Option<String>,
}

pub fn make_delete_constraints() -> Box<dyn Command> {
    Box::<DeleteConstraintsCommand>::default()
}

impl Command for DeleteConstraintsCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Select the objects to free")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let handles = selected(value, cx.drafting, cx.space, |_| None)?;
        let count = constraint::remove_on(cx.drafting, cx.space, &handles);
        if count == 0 {
            return Err("The selected objects have no constraints.".to_string());
        }
        self.note = Some(match count {
            1 => "1 constraint deleted.".to_string(),
            n => format!("{n} constraints deleted."),
        });
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Constraint Bar and Dynamic Constraint Display ---------------------------------

/// The command `constraint_bar`: the geometric constraints' symbols shown
/// or hidden. Transparent: a setting.
#[derive(Default)]
pub struct ConstraintBarCommand;

pub fn make_constraint_bar() -> Box<dyn Command> {
    Box::new(ConstraintBarCommand)
}

impl Command for ConstraintBarCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let other = if drafting.header.constraint_display.symbols {
            "hide"
        } else {
            "show"
        };
        Request::new(Ask::Choice, "Constraint symbols")
            .option("show", "Show all")
            .option("hide", "Hide all")
            .default(Value::Option(other.to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let shown = match value {
            Value::Option(id) if id == "show" => true,
            Value::Option(id) if id == "hide" => false,
            _ => return Err("Choose Show all or Hide all.".to_string()),
        };
        if cx.drafting.header.constraint_display.symbols != shown {
            cx.drafting.header_mut().constraint_display.symbols = shown;
        }
        Ok(Step::Done)
    }
}

/// The command `dynamic_constraint_display`: the dynamic dimensional
/// constraints shown or hidden. Transparent: a setting.
#[derive(Default)]
pub struct DynamicConstraintDisplayCommand;

pub fn make_dynamic_constraint_display() -> Box<dyn Command> {
    Box::new(DynamicConstraintDisplayCommand)
}

impl Command for DynamicConstraintDisplayCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let other = if drafting.header.constraint_display.dynamic {
            "hide"
        } else {
            "show"
        };
        Request::new(Ask::Choice, "Dynamic constraints")
            .option("show", "Show")
            .option("hide", "Hide")
            .default(Value::Option(other.to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let shown = match value {
            Value::Option(id) if id == "show" => true,
            Value::Option(id) if id == "hide" => false,
            _ => return Err("Choose Show or Hide.".to_string()),
        };
        if cx.drafting.header.constraint_display.dynamic != shown {
            cx.drafting.header_mut().constraint_display.dynamic = shown;
        }
        Ok(Step::Done)
    }
}

#[cfg(test)]
#[path = "constraint_cmds_tests.rs"]
mod tests;
