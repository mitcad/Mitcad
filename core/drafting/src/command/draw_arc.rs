// SPDX-License-Identifier: MIT
//! Arc (mitcad#4740): an `ARC` by the classic forms, each counter-clockwise
//! where the form does not say the way.
//!
//! - Three points: start, a second point on it, end.
//! - Start, Center, then End (its direction from the center), Angle (the
//!   included angle, negative clockwise) or Chord length.
//! - Start, End, then Center, Angle (included), Direction (the tangent at
//!   the start) or Radius.
//! - Center first, then Start and the end as after Start, Center.

use std::f64::consts::{PI, TAU};

use mitcad_geom2d::geometry::P2;

use super::draw::{
    add, add_entity, angle_of, arc_kind, arc_through, center_by_angle, cross, direction, dist,
    left, same_point, scale, sub, unit,
};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::space::{Drafting, SpaceId};

/// What Arc asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum ArcStep {
    #[default]
    Start,
    /// After the start point: the second point, Center or End.
    Second(P2),
    /// Three points: the end.
    ThirdEnd(P2, P2),
    /// Center first: the center, then the start point.
    CenterFirst,
    CenterThenStart(P2),
    /// Start and center known: the end point, Angle or Chord length.
    CenterEnd {
        start: P2,
        center: P2,
    },
    CenterAngle {
        start: P2,
        center: P2,
    },
    CenterChord {
        start: P2,
        center: P2,
    },
    /// Start, Center: the center.
    StartCenter(P2),
    /// Start, End: the end point, then the center, Angle, Direction or
    /// Radius.
    StartEnd(P2),
    EndThen {
        start: P2,
        end: P2,
    },
    EndAngle {
        start: P2,
        end: P2,
    },
    EndDirection {
        start: P2,
        end: P2,
    },
    EndRadius {
        start: P2,
        end: P2,
    },
}

/// The command `arc`.
#[derive(Default)]
pub struct ArcCommand {
    step: ArcStep,
}

/// A new run of Arc.
pub fn make_arc() -> Box<dyn Command> {
    Box::<ArcCommand>::default()
}

/// Draws the arc counter-clockwise from `start` to `end` (angles) and ends.
fn draw(
    center: P2,
    radius: f64,
    start: f64,
    end: f64,
    cx: &mut Context<'_>,
) -> Result<Step, String> {
    if radius <= 0.0 || !radius.is_finite() {
        return Err("An arc needs a radius more than 0.".to_string());
    }
    add_entity(cx, arc_kind(center, radius, start, end))?;
    Ok(Step::Done)
}

/// The arc about `center` from `start` turning `included` (negative:
/// clockwise).
fn by_angle(start: P2, center: P2, included: f64, cx: &mut Context<'_>) -> Result<Step, String> {
    if included == 0.0 || included.abs() >= TAU {
        return Err("An arc's included angle must be between 0 and a full turn.".to_string());
    }
    let radius = dist(center, start);
    let a = angle_of(center, start);
    if included > 0.0 {
        draw(center, radius, a, a + included, cx)
    } else {
        draw(center, radius, a + included, a, cx)
    }
}

/// The arc from `start` to `end` turning `included` (negative:
/// clockwise).
fn by_ends_and_angle(
    start: P2,
    end: P2,
    included: f64,
    cx: &mut Context<'_>,
) -> Result<Step, String> {
    if included == 0.0 || included.abs() >= TAU {
        return Err("An arc's included angle must be between 0 and a full turn.".to_string());
    }
    // A clockwise arc is the counter-clockwise one from the end.
    let (from, to, turn) = if included > 0.0 {
        (start, end, included)
    } else {
        (end, start, -included)
    };
    let center = center_by_angle(from, to, turn);
    draw(
        center,
        dist(center, from),
        angle_of(center, from),
        angle_of(center, to),
        cx,
    )
}

impl ArcCommand {
    fn angle(value: &Value) -> Result<f64, String> {
        match value {
            Value::Angle(a) => Ok(*a),
            _ => Err("Give an angle.".to_string()),
        }
    }

    fn point(value: &Value) -> Result<P2, String> {
        match value {
            Value::Point(p) => Ok(*p),
            _ => Err("Give a point.".to_string()),
        }
    }
}

impl Command for ArcCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            ArcStep::Start => Request::new(Ask::Point, "Start point").option("center", "Center"),
            ArcStep::Second(start) => Request::new(Ask::Point, "Second point")
                .base(Some(start))
                .option("center", "Center")
                .option("end", "End"),
            ArcStep::ThirdEnd(_, second) => {
                Request::new(Ask::Point, "End point").base(Some(second))
            }
            ArcStep::CenterFirst | ArcStep::StartCenter(_) => {
                Request::new(Ask::Point, "Center point")
            }
            ArcStep::CenterThenStart(center) => {
                Request::new(Ask::Point, "Start point").base(Some(center))
            }
            ArcStep::CenterEnd { center, .. } => Request::new(Ask::Point, "End point")
                .base(Some(center))
                .option("angle", "Angle")
                .option("chord", "Chord length"),
            ArcStep::CenterAngle { .. } | ArcStep::EndAngle { .. } => {
                Request::new(Ask::Angle, "Included angle")
            }
            ArcStep::CenterChord { start, .. } => {
                Request::new(Ask::Distance, "Length of chord").base(Some(start))
            }
            ArcStep::StartEnd(start) => Request::new(Ask::Point, "End point").base(Some(start)),
            ArcStep::EndThen { end, .. } => Request::new(Ask::Point, "Center point")
                .base(Some(end))
                .option("angle", "Angle")
                .option("direction", "Direction")
                .option("radius", "Radius"),
            ArcStep::EndDirection { start, .. } => {
                Request::new(Ask::Angle, "Tangent direction at the start point").base(Some(start))
            }
            ArcStep::EndRadius { end, .. } => Request::new(Ask::Distance, "Radius").base(Some(end)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if value == Value::Enter {
            return Ok(Step::Done);
        }
        let next = |this: &mut ArcCommand, step: ArcStep| {
            this.step = step;
            Ok(Step::Next)
        };
        match self.step {
            ArcStep::Start => match value {
                Value::Option(id) if id == "center" => next(self, ArcStep::CenterFirst),
                v => {
                    let p = Self::point(&v)?;
                    next(self, ArcStep::Second(p))
                }
            },
            ArcStep::Second(start) => match value {
                Value::Option(id) if id == "center" => next(self, ArcStep::StartCenter(start)),
                Value::Option(id) if id == "end" => next(self, ArcStep::StartEnd(start)),
                v => {
                    let p = Self::point(&v)?;
                    if same_point(p, start) {
                        return Err("Give a point other than the start point.".to_string());
                    }
                    next(self, ArcStep::ThirdEnd(start, p))
                }
            },
            ArcStep::ThirdEnd(start, second) => {
                let end = Self::point(&value)?;
                let Some((center, radius, a, b)) = arc_through(start, second, end) else {
                    return Err(
                        "The three points lie on a line: give another end point.".to_string()
                    );
                };
                draw(center, radius, a, b, cx)
            }
            ArcStep::CenterFirst => {
                let center = Self::point(&value)?;
                next(self, ArcStep::CenterThenStart(center))
            }
            ArcStep::CenterThenStart(center) | ArcStep::StartCenter(center) => {
                let other = Self::point(&value)?;
                if same_point(other, center) {
                    return Err("The center and the start point must differ.".to_string());
                }
                // Center first gave the center; Start, Center the start.
                let (start, center) = match self.step {
                    ArcStep::StartCenter(start) => (start, other),
                    _ => (other, center),
                };
                next(self, ArcStep::CenterEnd { start, center })
            }
            ArcStep::CenterEnd { start, center } => match value {
                Value::Option(id) if id == "angle" => {
                    next(self, ArcStep::CenterAngle { start, center })
                }
                Value::Option(id) if id == "chord" => {
                    next(self, ArcStep::CenterChord { start, center })
                }
                v => {
                    let end = Self::point(&v)?;
                    if same_point(end, center) {
                        return Err("The end point gives no direction from the center.".to_string());
                    }
                    let a = angle_of(center, start);
                    draw(center, dist(center, start), a, angle_of(center, end), cx)
                }
            },
            ArcStep::CenterAngle { start, center } => {
                let included = Self::angle(&value)?;
                by_angle(start, center, included, cx)
            }
            ArcStep::CenterChord { start, center } => {
                let Value::Distance(chord) = value else {
                    return Err("Give a length.".to_string());
                };
                let radius = dist(center, start);
                if chord == 0.0 || chord.abs() > 2.0 * radius {
                    return Err(
                        "A chord must be longer than 0 and at most the diameter.".to_string()
                    );
                }
                // Counter-clockwise; a negative chord the larger arc.
                let half = (chord.abs() / (2.0 * radius)).min(1.0).asin();
                let included = if chord > 0.0 {
                    2.0 * half
                } else {
                    TAU - 2.0 * half
                };
                by_angle(start, center, included, cx)
            }
            ArcStep::StartEnd(start) => {
                let end = Self::point(&value)?;
                if same_point(end, start) {
                    return Err("Give an end point other than the start point.".to_string());
                }
                next(self, ArcStep::EndThen { start, end })
            }
            ArcStep::EndThen { start, end } => match value {
                Value::Option(id) if id == "angle" => next(self, ArcStep::EndAngle { start, end }),
                Value::Option(id) if id == "direction" => {
                    next(self, ArcStep::EndDirection { start, end })
                }
                Value::Option(id) if id == "radius" => {
                    next(self, ArcStep::EndRadius { start, end })
                }
                v => {
                    let center = Self::point(&v)?;
                    if same_point(center, start) {
                        return Err("The center and the start point must differ.".to_string());
                    }
                    let (a, b) = (angle_of(center, start), angle_of(center, end));
                    draw(center, dist(center, start), a, b, cx)
                }
            },
            ArcStep::EndAngle { start, end } => {
                let included = Self::angle(&value)?;
                by_ends_and_angle(start, end, included, cx)
            }
            ArcStep::EndDirection { start, end } => {
                let tangent = direction(Self::angle(&value)?);
                let chord = sub(end, start);
                let half =
                    cross(tangent, chord).atan2(tangent[0] * chord[0] + tangent[1] * chord[1]);
                if half == 0.0 || half.abs() >= PI {
                    return Err("The direction points along the chord: give another.".to_string());
                }
                by_ends_and_angle(start, end, 2.0 * half, cx)
            }
            ArcStep::EndRadius { start, end } => {
                let Value::Distance(radius) = value else {
                    return Err("Give a radius.".to_string());
                };
                let half_chord = dist(start, end) / 2.0;
                if radius == 0.0 || radius.abs() < half_chord {
                    return Err(
                        "The radius must be at least half the distance between the points."
                            .to_string(),
                    );
                }
                // Counter-clockwise from the start; a negative radius the
                // larger arc.
                let reach = (radius * radius - half_chord * half_chord).max(0.0).sqrt();
                let middle = scale(add(start, end), 0.5);
                let side = scale(unit(left(sub(end, start))), reach);
                let center = if radius > 0.0 {
                    add(middle, side)
                } else {
                    sub(middle, side)
                };
                let (a, b) = (angle_of(center, start), angle_of(center, end));
                draw(center, radius.abs(), a, b, cx)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::super::draw::testing::{Typist, near, near_p, options, prompt};
    use super::*;
    use crate::entity::{Arc, EntityKind};

    fn arc_of(t: &Typist) -> Arc {
        match t.last() {
            EntityKind::Arc(a) => a,
            other => panic!("not an arc: {other:?}"),
        }
    }

    fn assert_arc(t: &Typist, center: P2, radius: f64, start: f64, end: f64) {
        let a = arc_of(t);
        assert!(
            near_p(a.center, center)
                && near(a.radius, radius)
                && near(a.start_angle, start)
                && near(a.end_angle, end),
            "{a:?}"
        );
    }

    #[test]
    fn arc_through_three_points() {
        let mut t = Typist::new();
        let r = t.typed("a");
        assert_eq!(r.command.as_deref(), Some("arc"));
        let r = t.typed("10,0");
        assert_eq!(options(&r), ["center", "end"]);
        let r = t.typed_all(&["0,10", "-10,0"]);
        assert!(r.ended.is_some() && r.before.is_some());
        assert_arc(&t, [0.0, 0.0], 10.0, 0.0, PI);
        // Clockwise through the point below: counter-clockwise from the end.
        t.typed_all(&["arc", "10,0", "0,-10", "-10,0"]);
        assert_arc(&t, [0.0, 0.0], 10.0, PI, 0.0);
    }

    #[test]
    fn arc_start_center_end_angle_and_chord() {
        let mut t = Typist::new();
        let r = t.typed_all(&["a", "10,0", "c", "0,0"]);
        assert_eq!(prompt(&r), "End point");
        t.typed("0,5");
        assert_arc(&t, [0.0, 0.0], 10.0, 0.0, FRAC_PI_2);
        t.typed_all(&["a", "10,0", "c", "0,0", "a", "-90"]);
        assert_arc(&t, [0.0, 0.0], 10.0, 3.0 * FRAC_PI_2, 0.0);
        // A chord as long as the radius: a sixth of the circle.
        t.typed_all(&["a", "10,0", "c", "0,0", "ch", "10"]);
        assert_arc(&t, [0.0, 0.0], 10.0, 0.0, PI / 3.0);
        // Center first.
        let r = t.typed_all(&["a", "c", "0,0"]);
        assert_eq!(prompt(&r), "Start point");
        t.typed_all(&["0,10", "-1,0"]);
        assert_arc(&t, [0.0, 0.0], 10.0, FRAC_PI_2, PI);
    }

    #[test]
    fn arc_start_end_then_center_angle_direction_or_radius() {
        let mut t = Typist::new();
        let r = t.typed_all(&["a", "10,0", "e", "0,10"]);
        assert_eq!(options(&r), ["angle", "direction", "radius"]);
        t.typed("0,0");
        assert_arc(&t, [0.0, 0.0], 10.0, 0.0, FRAC_PI_2);
        t.typed_all(&["a", "10,0", "e", "0,10", "a", "90"]);
        assert_arc(&t, [0.0, 0.0], 10.0, 0.0, FRAC_PI_2);
        // Leaving straight up from 10,0 to -10,0: the upper half circle.
        t.typed_all(&["a", "10,0", "e", "-10,0", "d", "90"]);
        assert_arc(&t, [0.0, 0.0], 10.0, 0.0, PI);
        // Leaving straight down: the lower half, clockwise from the start.
        t.typed_all(&["a", "10,0", "e", "-10,0", "d", "270"]);
        assert_arc(&t, [0.0, 0.0], 10.0, PI, 0.0);
        t.typed_all(&["a", "10,0", "e", "0,10", "r", "10"]);
        assert_arc(&t, [0.0, 0.0], 10.0, 0.0, FRAC_PI_2);
        let r = t.typed_all(&["a", "10,0", "e", "0,10", "r"]);
        assert_eq!(prompt(&r), "Radius");
        let r = t.typed("1");
        assert!(r.message.unwrap().contains("half the distance"));
    }
}
