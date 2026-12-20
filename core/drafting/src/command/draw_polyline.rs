// SPDX-License-Identifier: MIT
//! Polyline (mitcad#4740): one `LWPOLYLINE` from point to point, with
//! straight and arc segments and widths, until Enter, Esc or Close.
//!
//! - Line segments: Next point; Length draws one along the direction the
//!   last segment ended in.
//! - Arc segments (Arc, back with Line): each leaves in the direction the
//!   last segment ended in and ends at the point given; Second point gives
//!   an arc through two points instead.
//! - Width and Halfwidth set the next segment's starting and ending width;
//!   the segments after it take its ending width.
//! - Close draws the last segment back to the first point (an arc one in
//!   arc mode) and ends the command. The command line's `U` takes back the
//!   last segment or setting.

use mitcad_geom2d::geometry::P2;

use super::draw::{
    add, end_tangent, put_entity, same_point, scale, tangent_bulge, three_point_bulge, unit,
};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{EntityKind, Polyline, Vertex};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};

/// What the command asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Asking {
    /// The next point (a line's or an arc's end, by the mode).
    #[default]
    Point,
    /// Width's starting width, then its ending width.
    WidthStart,
    WidthEnd(f64),
    /// Halfwidth's: half the widths.
    HalfStart,
    HalfEnd(f64),
    /// Length's length of line.
    Length,
    /// Second point's point on the arc, then its end.
    ArcSecond,
    ArcEnd(P2),
}

/// The command `polyline`.
#[derive(Default)]
pub struct PolylineCommand {
    vertices: Vec<Vertex>,
    /// Arc segments next (Arc), else line segments.
    arc: bool,
    /// The next segment's starting and ending width.
    widths: (f64, f64),
    asking: Asking,
    entity: Option<Handle>,
}

/// A new run of Polyline.
pub fn make_polyline() -> Box<dyn Command> {
    Box::<PolylineCommand>::default()
}

impl PolylineCommand {
    fn segments(&self) -> usize {
        self.vertices.len().saturating_sub(1)
    }

    fn last(&self) -> Option<P2> {
        self.vertices.last().map(|v| v.at)
    }

    /// The direction the last segment ends in (along x before any).
    fn last_direction(&self) -> P2 {
        match self.vertices.as_slice() {
            [.., a, b] => end_tangent(a.at, b.at, a.bulge),
            _ => [1.0, 0.0],
        }
    }

    /// Draws a segment from the last point to `to` with `bulge`.
    fn segment(&mut self, to: P2, bulge: f64, cx: &mut Context<'_>) -> Result<(), String> {
        let Some(last) = self.vertices.last_mut() else {
            return Err("Give the start point first.".to_string());
        };
        if same_point(last.at, to) {
            return Err("A segment needs two different points: give another point.".to_string());
        }
        last.bulge = bulge;
        last.start_width = self.widths.0;
        last.end_width = self.widths.1;
        self.vertices.push(Vertex::at(to));
        // The segments after it take its ending width.
        self.widths.0 = self.widths.1;
        self.draw(false, cx)
    }

    /// Puts the polyline in the drawing as it is.
    fn draw(&mut self, closed: bool, cx: &mut Context<'_>) -> Result<(), String> {
        let kind = EntityKind::Polyline(Polyline {
            vertices: self.vertices.clone(),
            closed,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        });
        put_entity(cx, &mut self.entity, kind)
    }

    /// Close: the last segment back to the first point, then the end.
    fn close(&mut self, cx: &mut Context<'_>) -> Result<Step, String> {
        let first = self.vertices[0].at;
        let Some(last) = self.last() else {
            return Err("Give the start point first.".to_string());
        };
        let bulge = if self.arc {
            tangent_bulge(last, self.last_direction(), first)
        } else {
            0.0
        };
        let widths = self.widths;
        if let Some(v) = self.vertices.last_mut() {
            v.bulge = bulge;
            v.start_width = widths.0;
            v.end_width = widths.1;
        }
        self.draw(true, cx)?;
        Ok(Step::Done)
    }

    fn width(value: &Value) -> Result<f64, String> {
        match value {
            Value::Distance(w) if *w >= 0.0 => Ok(*w),
            Value::Distance(_) => Err("A width cannot be negative.".to_string()),
            _ => Err("Give a width.".to_string()),
        }
    }
}

impl Command for PolylineCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        let Some(last) = self.last() else {
            return Request::new(Ask::Point, "Start point");
        };
        let base = Some(last);
        match self.asking {
            Asking::Point => {
                let mut request = if self.arc {
                    Request::new(Ask::Point, "End point of arc").base(base)
                } else {
                    Request::new(Ask::Point, "Next point")
                        .base(base)
                        .option("arc", "Arc")
                };
                if self.segments() >= 2 || (self.arc && self.segments() >= 1) {
                    request = request.option("close", "Close");
                }
                request = request.option("halfwidth", "Halfwidth");
                request = if self.arc {
                    request
                        .option("line", "Line")
                        .option("second", "Second point")
                } else if self.segments() >= 1 {
                    request.option("length", "Length")
                } else {
                    request
                };
                request.option("width", "Width")
            }
            Asking::WidthStart => Request::new(Ask::Distance, "Starting width")
                .base(base)
                .default(Value::Distance(self.widths.0)),
            Asking::WidthEnd(start) => Request::new(Ask::Distance, "Ending width")
                .base(base)
                .default(Value::Distance(start)),
            Asking::HalfStart => Request::new(Ask::Distance, "Starting half-width")
                .base(base)
                .default(Value::Distance(self.widths.0 / 2.0)),
            Asking::HalfEnd(start) => Request::new(Ask::Distance, "Ending half-width")
                .base(base)
                .default(Value::Distance(start)),
            Asking::Length => Request::new(Ask::Distance, "Length of line").base(base),
            Asking::ArcSecond => Request::new(Ask::Point, "Second point on arc").base(base),
            Asking::ArcEnd(second) => {
                Request::new(Ask::Point, "End point of arc").base(Some(second))
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(last) = self.last() else {
            return match value {
                Value::Point(p) => {
                    self.vertices.push(Vertex::at(p));
                    Ok(Step::Next)
                }
                Value::Enter => Ok(Step::Done),
                _ => Err("Give the start point.".to_string()),
            };
        };
        match self.asking {
            Asking::Point => match value {
                Value::Point(p) => {
                    let bulge = if self.arc {
                        tangent_bulge(last, self.last_direction(), p)
                    } else {
                        0.0
                    };
                    self.segment(p, bulge, cx)?;
                    Ok(Step::Next)
                }
                Value::Option(id) => match id.as_str() {
                    "arc" => {
                        self.arc = true;
                        Ok(Step::Next)
                    }
                    "line" => {
                        self.arc = false;
                        Ok(Step::Next)
                    }
                    "close" if self.segments() >= 1 => self.close(cx),
                    "width" => {
                        self.asking = Asking::WidthStart;
                        Ok(Step::Next)
                    }
                    "halfwidth" => {
                        self.asking = Asking::HalfStart;
                        Ok(Step::Next)
                    }
                    "length" if self.segments() >= 1 => {
                        self.asking = Asking::Length;
                        Ok(Step::Next)
                    }
                    "second" if self.arc => {
                        self.asking = Asking::ArcSecond;
                        Ok(Step::Next)
                    }
                    _ => Err("This step has no such option.".to_string()),
                },
                Value::Enter => Ok(Step::Done),
                _ => Err("Give a point.".to_string()),
            },
            Asking::WidthStart => {
                let w = Self::width(&value)?;
                self.asking = Asking::WidthEnd(w);
                Ok(Step::Next)
            }
            Asking::WidthEnd(start) => {
                let w = Self::width(&value)?;
                self.widths = (start, w);
                self.asking = Asking::Point;
                Ok(Step::Next)
            }
            Asking::HalfStart => {
                let w = Self::width(&value)?;
                self.asking = Asking::HalfEnd(w);
                Ok(Step::Next)
            }
            Asking::HalfEnd(start) => {
                let w = Self::width(&value)?;
                self.widths = (2.0 * start, 2.0 * w);
                self.asking = Asking::Point;
                Ok(Step::Next)
            }
            Asking::Length => {
                let Value::Distance(d) = value else {
                    return Err("Give a length.".to_string());
                };
                if d <= 0.0 {
                    return Err("A length must be more than 0.".to_string());
                }
                let to = add(last, scale(unit(self.last_direction()), d));
                self.segment(to, 0.0, cx)?;
                self.asking = Asking::Point;
                Ok(Step::Next)
            }
            Asking::ArcSecond => {
                let Value::Point(p) = value else {
                    return Err("Give a point.".to_string());
                };
                if same_point(p, last) {
                    return Err("Give a point other than the last one.".to_string());
                }
                self.asking = Asking::ArcEnd(p);
                Ok(Step::Next)
            }
            Asking::ArcEnd(second) => {
                let Value::Point(p) = value else {
                    return Err("Give a point.".to_string());
                };
                let Some(bulge) = three_point_bulge(last, second, p) else {
                    return Err(
                        "The three points lie on a line: give another end point.".to_string()
                    );
                };
                self.segment(p, bulge, cx)?;
                self.asking = Asking::Point;
                Ok(Step::Next)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Ending;
    use super::super::draw::testing::{Typist, near, near_p, options, prompt};
    use super::*;

    fn polyline(t: &Typist) -> Polyline {
        match t.last() {
            EntityKind::Polyline(p) => p,
            other => panic!("not a polyline: {other:?}"),
        }
    }

    /// Lines, an arc, widths and Close make one closed polyline; `U`
    /// takes back the last segment.
    #[test]
    fn polyline_draws_lines_arcs_and_widths() {
        let mut t = Typist::new();
        let r = t.typed("pl");
        assert_eq!(r.command.as_deref(), Some("polyline"));
        assert_eq!(prompt(&r), "Start point");
        let r = t.typed("0,0");
        assert_eq!(options(&r), ["arc", "halfwidth", "width"]);
        // Width 1 from here on: Enter takes the starting width for the end.
        let r = t.typed_all(&["w", "1"]);
        assert_eq!(prompt(&r), "Ending width");
        assert!(r.prompt.as_ref().unwrap().default.is_some(), "{r:?}");
        t.enter();
        t.typed("10,0");
        assert_eq!(t.kinds().len(), 1, "one entity from the first segment");
        // A tangent arc up to 10,10: a half circle, bulge 1.
        let r = t.typed("a");
        assert_eq!(prompt(&r), "End point of arc");
        assert!(options(&r).contains(&"second".to_string()));
        t.typed("10,10");
        let p = polyline(&t);
        assert!(near(p.vertices[1].bulge, 1.0), "{p:?}");
        // Back to lines; a segment taken back with U and drawn again.
        t.typed_all(&["l", "0,20"]);
        assert_eq!(polyline(&t).vertices.len(), 4);
        t.typed("u");
        assert_eq!(polyline(&t).vertices.len(), 3);
        t.typed("0,10");
        let r = t.typed("c");
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(r.before.is_some(), "one undo step");
        let p = polyline(&t);
        assert!(p.closed);
        assert_eq!(t.kinds().len(), 1, "one entity for the whole command");
        let at: Vec<P2> = p.vertices.iter().map(|v| v.at).collect();
        assert_eq!(at, [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]);
        assert!(
            p.vertices
                .iter()
                .all(|v| v.start_width == 1.0 && v.end_width == 1.0)
        );
        assert!(p.vertices[2].bulge == 0.0 && p.vertices[3].bulge == 0.0);
    }

    /// Length goes on along the last segment, Halfwidth tapers it, Second
    /// point draws an arc through a point; Esc keeps what was drawn.
    #[test]
    fn polyline_length_halfwidth_and_three_point_arcs() {
        let mut t = Typist::new();
        t.typed_all(&["pl", "0,0", "10,0"]);
        let r = t.typed_all(&["len", "5"]);
        assert_eq!(prompt(&r), "Next point");
        assert!(near_p(polyline(&t).vertices[2].at, [15.0, 0.0]));
        t.typed_all(&["h", "1", "0"]);
        t.typed("15,5");
        let p = polyline(&t);
        assert!(near(p.vertices[2].start_width, 2.0) && near(p.vertices[2].end_width, 0.0));
        // An arc from 15,5 through 20,10 to 25,5: clockwise, bulge -1.
        t.typed_all(&["a", "s", "20,10", "25,5"]);
        let p = polyline(&t);
        assert!(near(p.vertices[3].bulge, -1.0), "{p:?}");
        // Three points on a line are refused, the step stays.
        t.typed_all(&["s", "30,5"]);
        let r = t.typed("35,5");
        assert!(r.message.as_deref().unwrap_or("").contains("on a line"));
        assert_eq!(prompt(&r), "End point of arc");
        let r = t.input(super::super::Input::Cancel);
        assert_eq!(r.ended, Some(Ending::Cancelled));
        let p = polyline(&t);
        assert_eq!(p.vertices.len(), 5);
        assert!(!p.closed);
    }
}
