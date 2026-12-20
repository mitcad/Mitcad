// SPDX-License-Identifier: MIT
//! Point, Construction Line and Ray (mitcad#4740).
//!
//! - Point: a `POINT` where it is given, drawn by the drawing's point
//!   style.
//! - Construction Line: an `XLINE` through a point and each through point
//!   after it until Enter; Horizontal and Vertical through each point
//!   given, Angle at an angle through each, Bisect halving the angle of a
//!   vertex and two points (one line for each end point after them).
//! - Ray: a `RAY` from a start point through each point after it until
//!   Enter.

use mitcad_geom2d::geometry::P2;

use super::draw::{add, add_entity, direction, left, same_point, sub, unit};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{EntityKind, InfiniteLine, Point};
use crate::space::{Drafting, SpaceId};

/// The command `point`.
#[derive(Default)]
pub struct PointCommand;

/// A new run of Point.
pub fn make_point() -> Box<dyn Command> {
    Box::new(PointCommand)
}

impl Command for PointCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Point, "Point")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Point(at) => {
                add_entity(cx, EntityKind::Point(Point { at, angle: 0.0 }))?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

/// Adds a construction line or, `ray`, a ray from `base` along
/// `direction` (of length 1).
fn infinite(base: P2, direction: P2, ray: bool, cx: &mut Context<'_>) -> Result<(), String> {
    let line = InfiniteLine { base, direction };
    let kind = if ray {
        EntityKind::Ray(line)
    } else {
        EntityKind::XLine(line)
    };
    add_entity(cx, kind).map(|_| ())
}

/// What Construction Line asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum XStep {
    #[default]
    First,
    /// Through points from a point.
    Through(P2),
    /// Through points in a direction (Horizontal, Vertical, Angle).
    Along(P2),
    Angle,
    BisectVertex,
    BisectStart(P2),
    BisectEnd(P2, P2),
}

/// The command `xline`.
#[derive(Default)]
pub struct XLineCommand {
    step: XStep,
}

/// A new run of Construction Line.
pub fn make_xline() -> Box<dyn Command> {
    Box::<XLineCommand>::default()
}

impl Command for XLineCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            XStep::First => Request::new(Ask::Point, "Point")
                .option("horizontal", "Horizontal")
                .option("vertical", "Vertical")
                .option("angle", "Angle")
                .option("bisect", "Bisect"),
            XStep::Through(base) => Request::new(Ask::Point, "Through point").base(Some(base)),
            XStep::Along(_) => Request::new(Ask::Point, "Through point"),
            XStep::Angle => Request::new(Ask::Angle, "Angle of the line"),
            XStep::BisectVertex => Request::new(Ask::Point, "Angle vertex point"),
            XStep::BisectStart(v) => Request::new(Ask::Point, "Angle start point").base(Some(v)),
            XStep::BisectEnd(v, _) => Request::new(Ask::Point, "Angle end point").base(Some(v)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if value == Value::Enter {
            return Ok(Step::Done);
        }
        self.step = match (self.step, value) {
            (XStep::First, Value::Option(id)) => match id.as_str() {
                "horizontal" => XStep::Along([1.0, 0.0]),
                "vertical" => XStep::Along([0.0, 1.0]),
                "angle" => XStep::Angle,
                "bisect" => XStep::BisectVertex,
                _ => return Err("This step has no such option.".to_string()),
            },
            (XStep::First, Value::Point(p)) => XStep::Through(p),
            (XStep::Through(base), Value::Point(p)) => {
                if same_point(base, p) {
                    return Err("Give a point other than the first.".to_string());
                }
                infinite(base, unit(sub(p, base)), false, cx)?;
                XStep::Through(base)
            }
            (XStep::Along(d), Value::Point(p)) => {
                infinite(p, d, false, cx)?;
                XStep::Along(d)
            }
            (XStep::Angle, Value::Angle(a)) => XStep::Along(direction(a)),
            (XStep::Angle, _) => return Err("Give an angle.".to_string()),
            (XStep::BisectVertex, Value::Point(v)) => XStep::BisectStart(v),
            (XStep::BisectStart(v), Value::Point(p)) => {
                if same_point(v, p) {
                    return Err("Give a point other than the vertex.".to_string());
                }
                XStep::BisectEnd(v, p)
            }
            (XStep::BisectEnd(v, start), Value::Point(p)) => {
                if same_point(v, p) {
                    return Err("Give a point other than the vertex.".to_string());
                }
                let a = unit(sub(start, v));
                let sum = add(a, unit(sub(p, v)));
                // Straight across: the bisector stands square to the arms.
                let d = if same_point(sum, [0.0, 0.0]) {
                    left(a)
                } else {
                    unit(sum)
                };
                infinite(v, d, false, cx)?;
                XStep::BisectEnd(v, start)
            }
            _ => return Err("Give a point.".to_string()),
        };
        Ok(Step::Next)
    }
}

/// The command `ray`.
#[derive(Default)]
pub struct RayCommand {
    start: Option<P2>,
}

/// A new run of Ray.
pub fn make_ray() -> Box<dyn Command> {
    Box::<RayCommand>::default()
}

impl Command for RayCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.start {
            None => Request::new(Ask::Point, "Start point"),
            Some(s) => Request::new(Ask::Point, "Through point").base(Some(s)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.start, value) {
            (_, Value::Enter) => Ok(Step::Done),
            (None, Value::Point(p)) => {
                self.start = Some(p);
                Ok(Step::Next)
            }
            (Some(s), Value::Point(p)) => {
                if same_point(s, p) {
                    return Err("Give a point other than the start point.".to_string());
                }
                infinite(s, unit(sub(p, s)), true, cx)?;
                Ok(Step::Next)
            }
            _ => Err("Give a point.".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_1_SQRT_2;

    use super::super::draw::testing::{Typist, near_p, options};
    use super::*;

    fn line_of(kind: EntityKind) -> (bool, InfiniteLine) {
        match kind {
            EntityKind::XLine(l) => (false, l),
            EntityKind::Ray(l) => (true, l),
            other => panic!("not a construction line: {other:?}"),
        }
    }

    #[test]
    fn point_draws_one_point() {
        let mut t = Typist::new();
        let r = t.typed_all(&["po", "3,4"]);
        assert!(r.ended.is_some() && r.before.is_some());
        assert_eq!(
            t.kinds(),
            [EntityKind::Point(Point {
                at: [3.0, 4.0],
                angle: 0.0
            })]
        );
    }

    #[test]
    fn construction_lines_through_points_level_at_an_angle_and_bisecting() {
        let mut t = Typist::new();
        let r = t.typed("xl");
        assert_eq!(r.command.as_deref(), Some("xline"));
        assert_eq!(options(&r), ["horizontal", "vertical", "angle", "bisect"]);
        t.typed_all(&["0,0", "10,10", "0,5"]);
        let r = t.enter();
        assert!(r.ended.is_some());
        let lines: Vec<_> = t.kinds().into_iter().map(line_of).collect();
        assert_eq!(lines.len(), 2);
        assert!(near_p(lines[0].1.direction, [FRAC_1_SQRT_2, FRAC_1_SQRT_2]));
        assert!(near_p(lines[1].1.direction, [0.0, 1.0]));
        t.typed_all(&["xl", "h", "0,7"]);
        t.enter();
        let (_, l) = line_of(t.last());
        assert!(near_p(l.base, [0.0, 7.0]) && near_p(l.direction, [1.0, 0.0]));
        t.typed_all(&["xl", "a", "90", "4,0"]);
        t.enter();
        assert!(near_p(line_of(t.last()).1.direction, [0.0, 1.0]));
        // Bisecting the right angle at the origin.
        t.typed_all(&["xl", "b", "0,0", "10,0", "0,10"]);
        t.enter();
        let (_, l) = line_of(t.last());
        assert!(near_p(l.direction, [FRAC_1_SQRT_2, FRAC_1_SQRT_2]));
    }

    #[test]
    fn rays_from_one_start_point() {
        let mut t = Typist::new();
        t.typed_all(&["ray", "1,1", "1,5", "5,1"]);
        let r = t.enter();
        assert!(r.ended.is_some() && r.before.is_some());
        let lines: Vec<_> = t.kinds().into_iter().map(line_of).collect();
        assert_eq!(lines.len(), 2);
        assert!(
            lines
                .iter()
                .all(|(ray, l)| *ray && near_p(l.base, [1.0, 1.0]))
        );
        assert!(near_p(lines[1].1.direction, [1.0, 0.0]));
    }
}
