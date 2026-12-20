// SPDX-License-Identifier: MIT
//! Circle and Donut (mitcad#4740).
//!
//! - Circle: a center and a radius (or Diameter); 3P, a circle through
//!   three points; 2P, the two ends of a diameter; Ttr, tangent to two
//!   lines, arcs or circles picked (the circle whose points of contact lie
//!   nearest the picks) with a radius. A `CIRCLE`.
//! - Donut: an inside and an outside diameter, then centers until Enter,
//!   each donut a closed `LWPOLYLINE` of two half circles as wide as the
//!   ring (inside diameter 0: a filled disc).

use mitcad_geom2d::geometry::P2;

use super::draw::{
    Tangent, add_entity, circle_through, dist, same_point, scale, tangent_of,
    tangent_tangent_radius,
};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Circle, EntityKind, Polyline, Vertex};
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};

/// What Circle asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum CircleStep {
    #[default]
    Center,
    Radius(P2),
    Diameter(P2),
    Three(Option<P2>, Option<P2>),
    Two(Option<P2>),
    TangentFirst,
    TangentSecond(Tangent, P2),
    TangentRadius((Tangent, P2), (Tangent, P2)),
}

/// The command `circle`.
#[derive(Default)]
pub struct CircleCommand {
    step: CircleStep,
}

/// A new run of Circle.
pub fn make_circle() -> Box<dyn Command> {
    Box::<CircleCommand>::default()
}

/// Draws a circle and ends the command.
fn circle(center: P2, radius: f64, cx: &mut Context<'_>) -> Result<Step, String> {
    if radius <= 0.0 || !radius.is_finite() {
        return Err("A circle needs a radius more than 0.".to_string());
    }
    add_entity(cx, EntityKind::Circle(Circle { center, radius }))?;
    Ok(Step::Done)
}

/// The line, arc or circle picked at `at` in the command's space, as a
/// curve to be tangent to.
fn picked_tangent(at: P2, cx: &Context<'_>) -> Result<Tangent, String> {
    let space = cx
        .drafting
        .space(cx.space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    // The pick reaches a hundredth of what the space holds.
    let size = space
        .bounds()
        .filter(Rect::is_finite)
        .map_or(1.0, |r| r.size());
    let tolerance = (size * 0.01).max(1e-6);
    let not_found = || "Pick a line, an arc or a circle.".to_string();
    let pick = space.pick(at, tolerance).ok_or_else(not_found)?;
    let entity = space.get(pick.handle).ok_or_else(not_found)?;
    tangent_of(&entity.kind.outline(), at).ok_or_else(not_found)
}

impl Command for CircleCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            CircleStep::Center => Request::new(Ask::Point, "Center point")
                .option("3p", "3P")
                .option("2p", "2P")
                .option("ttr", "Ttr"),
            CircleStep::Radius(center) => Request::new(Ask::Distance, "Radius")
                .base(Some(center))
                .option("diameter", "Diameter"),
            CircleStep::Diameter(center) => {
                Request::new(Ask::Distance, "Diameter").base(Some(center))
            }
            CircleStep::Three(None, _) => Request::new(Ask::Point, "First point on circle"),
            CircleStep::Three(Some(a), None) => {
                Request::new(Ask::Point, "Second point on circle").base(Some(a))
            }
            CircleStep::Three(Some(_), Some(b)) => {
                Request::new(Ask::Point, "Third point on circle").base(Some(b))
            }
            CircleStep::Two(None) => Request::new(Ask::Point, "First end of diameter"),
            CircleStep::Two(Some(a)) => {
                Request::new(Ask::Point, "Second end of diameter").base(Some(a))
            }
            CircleStep::TangentFirst => {
                Request::new(Ask::Point, "Point on object for first tangent")
            }
            CircleStep::TangentSecond(..) => {
                Request::new(Ask::Point, "Point on object for second tangent")
            }
            CircleStep::TangentRadius(..) => Request::new(Ask::Distance, "Radius of circle"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.step, value) {
            (CircleStep::Center, Value::Point(p)) => {
                self.step = CircleStep::Radius(p);
                Ok(Step::Next)
            }
            (CircleStep::Center, Value::Option(id)) => {
                self.step = match id.as_str() {
                    "3p" => CircleStep::Three(None, None),
                    "2p" => CircleStep::Two(None),
                    "ttr" => CircleStep::TangentFirst,
                    _ => return Err("This step has no such option.".to_string()),
                };
                Ok(Step::Next)
            }
            (CircleStep::Radius(center), Value::Distance(r)) => circle(center, r, cx),
            (CircleStep::Radius(center), Value::Option(id)) if id == "diameter" => {
                self.step = CircleStep::Diameter(center);
                Ok(Step::Next)
            }
            (CircleStep::Diameter(center), Value::Distance(d)) => circle(center, d / 2.0, cx),
            (CircleStep::Three(None, _), Value::Point(p)) => {
                self.step = CircleStep::Three(Some(p), None);
                Ok(Step::Next)
            }
            (CircleStep::Three(Some(a), None), Value::Point(p)) => {
                if same_point(a, p) {
                    return Err("Give a point other than the first.".to_string());
                }
                self.step = CircleStep::Three(Some(a), Some(p));
                Ok(Step::Next)
            }
            (CircleStep::Three(Some(a), Some(b)), Value::Point(p)) => {
                let Some((center, radius)) = circle_through(a, b, p) else {
                    return Err("The three points lie on a line: give another point.".to_string());
                };
                circle(center, radius, cx)
            }
            (CircleStep::Two(None), Value::Point(p)) => {
                self.step = CircleStep::Two(Some(p));
                Ok(Step::Next)
            }
            (CircleStep::Two(Some(a)), Value::Point(p)) => {
                circle(scale([a[0] + p[0], a[1] + p[1]], 0.5), dist(a, p) / 2.0, cx)
            }
            (CircleStep::TangentFirst, Value::Point(p)) => {
                let tangent = picked_tangent(p, cx)?;
                self.step = CircleStep::TangentSecond(tangent, p);
                Ok(Step::Next)
            }
            (CircleStep::TangentSecond(first, at), Value::Point(p)) => {
                let tangent = picked_tangent(p, cx)?;
                self.step = CircleStep::TangentRadius((first, at), (tangent, p));
                Ok(Step::Next)
            }
            (CircleStep::TangentRadius(first, second), Value::Distance(r)) => {
                if r <= 0.0 || !r.is_finite() {
                    return Err("A circle needs a radius more than 0.".to_string());
                }
                let Some(center) = tangent_tangent_radius(first, second, r) else {
                    return Err(
                        "No circle of that radius touches both: give another radius.".to_string(),
                    );
                };
                circle(center, r, cx)
            }
            (_, Value::Enter) => Ok(Step::Done),
            (CircleStep::Radius(_) | CircleStep::Diameter(_), _) => {
                Err("Give a length.".to_string())
            }
            (CircleStep::TangentRadius(..), _) => Err("Give a radius.".to_string()),
            _ => Err("Give a point.".to_string()),
        }
    }
}

/// What Donut asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum DonutStep {
    #[default]
    Inside,
    Outside(f64),
    Center(f64, f64),
}

/// The command `donut`.
#[derive(Default)]
pub struct DonutCommand {
    step: DonutStep,
}

/// A new run of Donut.
pub fn make_donut() -> Box<dyn Command> {
    Box::<DonutCommand>::default()
}

/// The classic diameters a donut starts with, in the drawing's unit.
const INSIDE: f64 = 0.5;
const OUTSIDE: f64 = 1.0;

impl Command for DonutCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            DonutStep::Inside => {
                Request::new(Ask::Distance, "Inside diameter").default(Value::Distance(INSIDE))
            }
            DonutStep::Outside(inside) => Request::new(Ask::Distance, "Outside diameter")
                .default(Value::Distance(OUTSIDE.max(inside * 2.0))),
            DonutStep::Center(..) => Request::new(Ask::Point, "Center of donut"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.step, value) {
            (DonutStep::Inside, Value::Distance(d)) => {
                if d < 0.0 {
                    return Err("A diameter cannot be negative.".to_string());
                }
                self.step = DonutStep::Outside(d);
                Ok(Step::Next)
            }
            (DonutStep::Outside(inside), Value::Distance(d)) => {
                if d <= inside {
                    return Err(
                        "The outside diameter must be larger than the inside one.".to_string()
                    );
                }
                self.step = DonutStep::Center(inside, d);
                Ok(Step::Next)
            }
            (DonutStep::Center(inside, outside), Value::Point(c)) => {
                // Two half circles through the middle of the ring, as wide
                // as the ring.
                let middle = (inside + outside) / 4.0;
                let width = (outside - inside) / 2.0;
                let half = |x: f64| Vertex {
                    at: [c[0] + x, c[1]],
                    bulge: 1.0,
                    start_width: 0.0,
                    end_width: 0.0,
                };
                add_entity(
                    cx,
                    EntityKind::Polyline(Polyline {
                        vertices: vec![half(-middle), half(middle)],
                        closed: true,
                        width,
                        linetype_gen: false,
                        curve: None,
                    }),
                )?;
                Ok(Step::Next)
            }
            (_, Value::Enter) => Ok(Step::Done),
            (DonutStep::Center(..), _) => Err("Give a point.".to_string()),
            _ => Err("Give a length.".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::testing::{Typist, near, near_p, prompt};
    use super::*;

    fn circle_of(kind: EntityKind) -> Circle {
        match kind {
            EntityKind::Circle(c) => c,
            other => panic!("not a circle: {other:?}"),
        }
    }

    /// Each form of Circle draws one `CIRCLE` and ends.
    #[test]
    fn circle_draws_by_center_three_points_two_points_and_tangents() {
        let mut t = Typist::new();
        let r = t.typed("c");
        assert_eq!(r.command.as_deref(), Some("circle"));
        assert_eq!(prompt(&r), "Center point");
        let r = t.typed_all(&["10,10", "5"]);
        assert!(r.ended.is_some() && r.before.is_some(), "one undo step");
        let c = circle_of(t.last());
        assert!(near_p(c.center, [10.0, 10.0]) && near(c.radius, 5.0));

        // Diameter; a click measured from the center for the radius.
        t.typed_all(&["circle", "0,0", "d", "8"]);
        assert!(near(circle_of(t.last()).radius, 4.0));
        t.typed_all(&["c", "0,0"]);
        t.click([3.0, 4.0]);
        assert!(near(circle_of(t.last()).radius, 5.0));

        // 3P and 2P.
        t.typed_all(&["c", "3p", "10,0", "0,10", "-10,0"]);
        let c = circle_of(t.last());
        assert!(near_p(c.center, [0.0, 0.0]) && near(c.radius, 10.0));
        t.typed_all(&["c", "3p", "0,0", "1,1"]);
        let r = t.typed("2,2");
        assert!(r.message.unwrap().contains("on a line"));
        t.input(super::super::Input::Cancel);
        t.typed_all(&["c", "2p", "0,0", "6,8"]);
        let c = circle_of(t.last());
        assert!(near_p(c.center, [3.0, 4.0]) && near(c.radius, 5.0));
    }

    #[test]
    fn circle_ttr_touches_the_two_lines_picked() {
        let mut t = Typist::new();
        t.typed_all(&["l", "0,0", "100,0", ""]);
        t.typed_all(&["l", "0,0", "0,100", ""]);
        let before = t.kinds().len();
        let r = t.typed_all(&["c", "ttr", "40,0"]);
        assert_eq!(prompt(&r), "Point on object for second tangent");
        let r = t.typed_all(&["0,30", "10"]);
        assert!(r.ended.is_some());
        assert_eq!(t.kinds().len(), before + 1);
        let c = circle_of(t.last());
        assert!(
            near_p(c.center, [10.0, 10.0]) && near(c.radius, 10.0),
            "{c:?}"
        );
        // Nothing there to touch: refused in words.
        let r = t.typed_all(&["c", "ttr"]);
        assert_eq!(prompt(&r), "Point on object for first tangent");
        let r = t.typed("500,500");
        assert!(r.message.unwrap().contains("Pick a line"));
    }

    #[test]
    fn donut_draws_rings_until_enter() {
        let mut t = Typist::new();
        let r = t.typed("do");
        assert_eq!(r.command.as_deref(), Some("donut"));
        let r = t.typed_all(&["4", "10"]);
        assert_eq!(prompt(&r), "Center of donut");
        t.typed_all(&["0,0", "20,0"]);
        let r = t.enter();
        assert!(r.ended.is_some() && r.before.is_some());
        let kinds = t.kinds();
        assert_eq!(kinds.len(), 2);
        let EntityKind::Polyline(p) = &kinds[1] else {
            panic!("{:?}", kinds[1]);
        };
        assert!(p.closed && near(p.width, 3.0));
        assert!(near_p(p.vertices[0].at, [16.5, 0.0]) && near_p(p.vertices[1].at, [23.5, 0.0]));
        assert!(p.vertices.iter().all(|v| v.bulge == 1.0));
        // The outside must be larger than the inside.
        t.typed_all(&["donut", "10"]);
        let r = t.typed("5");
        assert!(r.message.unwrap().contains("larger"));
    }
}
