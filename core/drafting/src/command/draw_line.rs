// SPDX-License-Identifier: MIT
//! Line (mitcad#4735, the first of the draw commands of mitcad#4740): lines
//! from point to point, each segment a `LINE` of its own, until Enter, Esc
//! or Close. The command line's own `U` takes back the last segment.

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{EntityKind, Line};
use crate::space::{Drafting, SpaceId};

/// The command `line`: a first point, then next points.
#[derive(Default)]
pub struct LineCommand {
    /// The first point given: where Close goes back to.
    first: Option<P2>,
    /// The last point given: where the next segment starts.
    last: Option<P2>,
    /// How many segments it has drawn.
    segments: usize,
}

impl LineCommand {
    /// Draws a segment from the last point to `to`.
    fn segment(&mut self, from: P2, to: P2, cx: &mut Context<'_>) -> Result<(), String> {
        if from == to {
            return Err("A line needs two different points: give another point.".to_string());
        }
        let common = cx.drafting.new_common();
        cx.drafting
            .add(
                cx.space,
                common,
                EntityKind::Line(Line {
                    start: from,
                    end: to,
                }),
            )
            .ok_or_else(|| "The drawing has no such space.".to_string())?;
        self.segments += 1;
        self.last = Some(to);
        Ok(())
    }
}

/// A new run of Line.
pub fn make_line() -> Box<dyn Command> {
    Box::<LineCommand>::default()
}

impl Command for LineCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.last {
            None => Request::new(Ask::Point, "First point"),
            Some(last) => {
                let request = Request::new(Ask::Point, "Next point").base(Some(last));
                // Close needs two segments to close a figure.
                if self.segments >= 2 {
                    request.option("close", "Close")
                } else {
                    request
                }
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (value, self.last) {
            (Value::Point(p), None) => {
                self.first = Some(p);
                self.last = Some(p);
                Ok(Step::Next)
            }
            (Value::Point(p), Some(last)) => {
                self.segment(last, p, cx)?;
                Ok(Step::Next)
            }
            (Value::Option(id), Some(last)) if id == "close" && self.segments >= 2 => {
                let Some(first) = self.first else {
                    return Err("Close needs a first point.".to_string());
                };
                self.segment(last, first, cx)?;
                Ok(Step::Done)
            }
            (Value::Enter, _) => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CommandLine, Ending, Input, Registry};
    use super::*;

    fn text(t: &str) -> Input {
        Input::Text {
            text: t.to_string(),
            cursor: None,
        }
    }

    fn lines(drafting: &Drafting) -> Vec<(P2, P2)> {
        drafting
            .model
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Line(l) => Some((l.start, l.end)),
                _ => None,
            })
            .collect()
    }

    /// Typed by its alias, given points, a segment taken back with `U`,
    /// closed; Enter and Esc end it, each keeping what it drew.
    #[test]
    fn line_draws_a_line_per_segment() {
        let mut drafting = Drafting::new();
        let model = SpaceId::Model;
        let mut line = CommandLine::new(Registry::standard());

        let r = line.input(&mut drafting, &model, text("L"));
        assert_eq!(r.command.as_deref(), Some("line"));
        assert_eq!(r.prompt.as_ref().unwrap().prompt, "First point");
        line.input(&mut drafting, &model, text("0,0"));
        let r = line.input(&mut drafting, &model, text("10,0"));
        assert_eq!(r.prompt.as_ref().unwrap().prompt, "Next point");
        assert!(
            r.prompt.as_ref().unwrap().options.is_empty(),
            "no Close yet"
        );
        let r = line.input(&mut drafting, &model, text("@0,5"));
        assert_eq!(r.prompt.unwrap().options[0].id, "close");
        assert_eq!(
            lines(&drafting),
            [([0.0, 0.0], [10.0, 0.0]), ([10.0, 0.0], [10.0, 5.0])]
        );
        // U takes back the last segment, Close needs two again.
        let r = line.input(&mut drafting, &model, text("u"));
        assert_eq!(lines(&drafting).len(), 1);
        assert_eq!(r.prompt.as_ref().unwrap().base, Some([10.0, 0.0]));
        line.input(&mut drafting, &model, text("10,10"));
        let r = line.input(&mut drafting, &model, text("c"));
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(r.before.is_some(), "one undo step");
        assert_eq!(
            lines(&drafting),
            [
                ([0.0, 0.0], [10.0, 0.0]),
                ([10.0, 0.0], [10.0, 10.0]),
                ([10.0, 10.0], [0.0, 0.0])
            ]
        );

        // Enter on an empty line repeats it; a point twice is refused; Esc
        // keeps the segment drawn.
        let r = line.input(&mut drafting, &model, Input::Enter);
        assert_eq!(r.command.as_deref(), Some("line"));
        line.input(&mut drafting, &model, text("20,0"));
        let r = line.input(&mut drafting, &model, text("20,0"));
        assert!(r.message.unwrap().contains("two different points"));
        line.input(&mut drafting, &model, text("30,0"));
        let r = line.input(&mut drafting, &model, Input::Cancel);
        assert_eq!(r.ended, Some(Ending::Cancelled));
        assert_eq!(lines(&drafting).len(), 4);
        // Enter at the first point ends it without a line.
        line.input(&mut drafting, &model, Input::Repeat);
        let r = line.input(&mut drafting, &model, Input::Enter);
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(r.before.is_none(), "nothing drawn: no undo step");
    }
}
