// SPDX-License-Identifier: MIT
//! Ellipse (mitcad#4740): an `ELLIPSE` by an axis's two ends (or, with
//! Center, its center and one end) and the distance to the other axis (or
//! Rotation about the first axis); with Arc, an elliptical arc between a
//! start and an end angle (or Included angle), its angles the directions
//! from the center, counter-clockwise, as Arc's are.

use std::f64::consts::TAU;

use mitcad_geom2d::geometry::P2;

use super::draw::{add_entity, dist, left, normal_angle, same_point, scale, sub, unit};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Ellipse, EntityKind};
use crate::space::{Drafting, SpaceId};

/// What Ellipse asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum EllipseStep {
    #[default]
    AxisEnd,
    OtherEnd(P2),
    Center,
    CenterAxisEnd(P2),
    /// The center and the end of the first axis known.
    OtherAxis(P2, P2),
    Rotation(P2, P2),
    /// An arc's ellipse known: its start angle, then its end (or
    /// Included angle) from the start angle.
    StartAngle,
    EndAngle(f64),
    Included(f64),
}

/// The command `ellipse`.
#[derive(Default)]
pub struct EllipseCommand {
    step: EllipseStep,
    /// Arc: an elliptical arc.
    arc: bool,
    /// An arc's ellipse, its angles asked for.
    ellipse: Option<Ellipse>,
}

/// A new run of Ellipse.
pub fn make_ellipse() -> Box<dyn Command> {
    Box::<EllipseCommand>::default()
}

/// The ellipse about `center` with one axis to `end` and the other
/// `other` from the center: the longer one its major axis.
fn ellipse(center: P2, end: P2, other: f64) -> Result<Ellipse, String> {
    let first = sub(end, center);
    let a = dist(center, end);
    if a == 0.0 {
        return Err("The axis needs two different points.".to_string());
    }
    if other <= 0.0 || !other.is_finite() {
        return Err("The other axis must be longer than 0.".to_string());
    }
    let (major_axis, ratio) = if other <= a {
        (first, other / a)
    } else {
        (scale(unit(left(first)), other), a / other)
    };
    Ok(Ellipse {
        center,
        major_axis,
        ratio,
        start: 0.0,
        end: TAU,
    })
}

/// The parameter of the ellipse's point in the direction `angle` from its
/// center.
fn parameter(e: &Ellipse, angle: f64) -> f64 {
    let theta = angle - e.major_axis[1].atan2(e.major_axis[0]);
    normal_angle(theta.sin().atan2(e.ratio * theta.cos()))
}

impl Command for EllipseCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            EllipseStep::AxisEnd => {
                let request = if self.arc {
                    Request::new(Ask::Point, "Axis endpoint of elliptical arc")
                } else {
                    Request::new(Ask::Point, "Axis endpoint").option("arc", "Arc")
                };
                request.option("center", "Center")
            }
            EllipseStep::OtherEnd(a) => {
                Request::new(Ask::Point, "Other endpoint of axis").base(Some(a))
            }
            EllipseStep::Center => Request::new(Ask::Point, "Center of ellipse"),
            EllipseStep::CenterAxisEnd(c) => {
                Request::new(Ask::Point, "Endpoint of axis").base(Some(c))
            }
            EllipseStep::OtherAxis(c, _) => Request::new(Ask::Distance, "Distance to other axis")
                .base(Some(c))
                .option("rotation", "Rotation"),
            EllipseStep::Rotation(c, _) => {
                Request::new(Ask::Angle, "Rotation around the first axis").base(Some(c))
            }
            EllipseStep::StartAngle => Request::new(Ask::Angle, "Start angle")
                .base(self.ellipse.as_ref().map(|e| e.center)),
            EllipseStep::EndAngle(_) => Request::new(Ask::Angle, "End angle")
                .base(self.ellipse.as_ref().map(|e| e.center))
                .option("included", "Included angle"),
            EllipseStep::Included(..) => Request::new(Ask::Angle, "Included angle for arc"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if value == Value::Enter {
            return Ok(Step::Done);
        }
        let step = match (self.step, value) {
            (EllipseStep::AxisEnd, Value::Option(id)) => match id.as_str() {
                "arc" => {
                    self.arc = true;
                    EllipseStep::AxisEnd
                }
                "center" => EllipseStep::Center,
                _ => return Err("This step has no such option.".to_string()),
            },
            (EllipseStep::AxisEnd, Value::Point(p)) => EllipseStep::OtherEnd(p),
            (EllipseStep::OtherEnd(a), Value::Point(b)) => {
                if same_point(a, b) {
                    return Err("The axis needs two different points.".to_string());
                }
                EllipseStep::OtherAxis(scale([a[0] + b[0], a[1] + b[1]], 0.5), b)
            }
            (EllipseStep::Center, Value::Point(c)) => EllipseStep::CenterAxisEnd(c),
            (EllipseStep::CenterAxisEnd(c), Value::Point(p)) => {
                if same_point(c, p) {
                    return Err("The axis needs two different points.".to_string());
                }
                EllipseStep::OtherAxis(c, p)
            }
            (EllipseStep::OtherAxis(c, end), Value::Option(id)) if id == "rotation" => {
                EllipseStep::Rotation(c, end)
            }
            (EllipseStep::OtherAxis(c, end), Value::Distance(d)) => {
                let e = ellipse(c, end, d)?;
                return self.finish(e, cx);
            }
            (EllipseStep::Rotation(c, end), Value::Angle(r)) => {
                // Turned about the first axis, the circle of its length
                // shows as an ellipse that much narrower.
                let r = r.rem_euclid(TAU);
                let narrow = r.cos().abs();
                if narrow < 1e-3 {
                    return Err("The rotation must be less than 89.9°.".to_string());
                }
                let e = ellipse(c, end, dist(c, end) * narrow)?;
                return self.finish(e, cx);
            }
            (EllipseStep::StartAngle, Value::Angle(a)) => EllipseStep::EndAngle(a),
            (EllipseStep::EndAngle(start), Value::Option(id)) if id == "included" => {
                EllipseStep::Included(start)
            }
            (EllipseStep::EndAngle(start), Value::Angle(end)) => {
                return self.arc(start, end, cx);
            }
            (EllipseStep::Included(start), Value::Angle(turn)) => {
                if turn == 0.0 || turn.abs() >= TAU {
                    return Err("An included angle must be between 0 and a full turn.".to_string());
                }
                return if turn > 0.0 {
                    self.arc(start, start + turn, cx)
                } else {
                    self.arc(start + turn, start, cx)
                };
            }
            (EllipseStep::OtherAxis(..), _) => return Err("Give a length.".to_string()),
            (
                EllipseStep::Rotation(..)
                | EllipseStep::StartAngle
                | EllipseStep::EndAngle(_)
                | EllipseStep::Included(..),
                _,
            ) => return Err("Give an angle.".to_string()),
            _ => return Err("Give a point.".to_string()),
        };
        self.step = step;
        Ok(Step::Next)
    }
}

impl EllipseCommand {
    /// The ellipse made: drawn, or with Arc its angles asked for next.
    fn finish(&mut self, e: Ellipse, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.arc {
            self.ellipse = Some(e);
            self.step = EllipseStep::StartAngle;
            return Ok(Step::Next);
        }
        add_entity(cx, EntityKind::Ellipse(e))?;
        Ok(Step::Done)
    }

    /// Draws the elliptical arc counter-clockwise from the direction
    /// `start` to `end` and ends.
    fn arc(&self, start: f64, end: f64, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(e) = self.ellipse.clone() else {
            return Err("Give the ellipse first.".to_string());
        };
        let (s, t) = (parameter(&e, start), parameter(&e, end));
        if (s - t).abs() < 1e-12 {
            return Err("The start and end angles are the same: give another.".to_string());
        }
        let end = if t > s { t } else { t + TAU };
        add_entity(cx, EntityKind::Ellipse(Ellipse { start: s, end, ..e }))?;
        Ok(Step::Done)
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::super::draw::testing::{Typist, near, near_p, prompt};
    use super::*;

    fn ellipse_of(t: &Typist) -> Ellipse {
        match t.last() {
            EntityKind::Ellipse(e) => e,
            other => panic!("not an ellipse: {other:?}"),
        }
    }

    #[test]
    fn ellipse_by_axis_center_and_rotation() {
        let mut t = Typist::new();
        let r = t.typed("el");
        assert_eq!(r.command.as_deref(), Some("ellipse"));
        let r = t.typed_all(&["0,0", "20,0"]);
        assert_eq!(prompt(&r), "Distance to other axis");
        let r = t.typed("5");
        assert!(r.ended.is_some() && r.before.is_some());
        let e = ellipse_of(&t);
        assert!(near_p(e.center, [10.0, 0.0]) && near_p(e.major_axis, [10.0, 0.0]));
        assert!(near(e.ratio, 0.5) && near(e.start, 0.0) && near(e.end, TAU));
        // The other axis longer: it is the major one.
        t.typed_all(&["el", "c", "0,0", "5,0", "10"]);
        let e = ellipse_of(&t);
        assert!(
            near_p(e.major_axis, [0.0, 10.0]) && near(e.ratio, 0.5),
            "{e:?}"
        );
        // Rotation 60°: half as wide.
        t.typed_all(&["el", "0,0", "20,0", "r", "60"]);
        assert!(near(ellipse_of(&t).ratio, 0.5));
    }

    #[test]
    fn elliptical_arc_between_angles() {
        let mut t = Typist::new();
        let r = t.typed_all(&["el", "a"]);
        assert_eq!(prompt(&r), "Axis endpoint of elliptical arc");
        let r = t.typed_all(&["-10,0", "10,0", "5"]);
        assert_eq!(prompt(&r), "Start angle");
        let r = t.typed_all(&["0", "90"]);
        assert!(r.ended.is_some());
        let e = ellipse_of(&t);
        assert!(near(e.start, 0.0) && near(e.end, PI / 2.0), "{e:?}");
        // Included angle: the lower half.
        t.typed_all(&["el", "a", "-10,0", "10,0", "5", "180", "i", "180"]);
        let e = ellipse_of(&t);
        assert!(near(e.start, PI) && near(e.end, TAU), "{e:?}");
        // A direction maps to the point of the ellipse that way: 45° on
        // an ellipse twice as wide as high lies at x = y.
        t.typed_all(&["el", "a", "-10,0", "10,0", "5", "0", "45"]);
        let e = ellipse_of(&t);
        let p = [10.0 * e.end.cos(), 5.0 * e.end.sin()];
        assert!(near(p[0], p[1]), "{p:?}");
    }
}
