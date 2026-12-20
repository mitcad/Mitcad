// SPDX-License-Identifier: MIT
//! Zoom and Pan (mitcad#4737): the view commands of the command line,
//! transparent, so that they run during another command too (`'zoom`
//! while a line asks for its next point). They change no drawing: the
//! command line's response gives the view its change (`Response::view`),
//! and no undo step comes of them.

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::space::{Drafting, SpaceId};

/// What a view command asks the view to do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum ViewChange {
    /// Show the whole space (its extents).
    Extents,
    /// Show this window (in the space's coordinates).
    Window { min: P2, max: P2 },
    /// Zoom about the view's middle: 2 shows things twice as large.
    Scale { factor: f64 },
    /// Back to the view before the last change.
    Previous,
    /// Move what the view shows by this much (in the space's coordinates):
    /// what was at a point is at the point plus `by`.
    Pan { by: P2 },
    /// A named view restored (mitcad#5226): show this window of its space
    /// (the sheet's paper space of key `paper`, else the model space), the
    /// caller switching to that space where it shows another.
    Restore {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paper: Option<String>,
        min: P2,
        max: P2,
    },
}

/// The command `zoom`: a window by two corners, or one of its options.
#[derive(Default)]
pub struct ZoomCommand {
    first: Option<P2>,
    change: Option<ViewChange>,
}

/// A new run of Zoom.
pub fn make_zoom() -> Box<dyn Command> {
    Box::<ZoomCommand>::default()
}

impl Command for ZoomCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.first {
            None => Request::new(Ask::Point, "First corner of the window")
                .option("extents", "Extents")
                .option("previous", "Previous")
                .option("in", "In")
                .option("out", "Out"),
            Some(first) => Request::new(Ask::Point, "Opposite corner").base(Some(first)),
        }
    }

    fn take(&mut self, value: Value, _cx: &mut Context<'_>) -> Result<Step, String> {
        match (value, self.first) {
            (Value::Point(p), None) => {
                self.first = Some(p);
                Ok(Step::Next)
            }
            (Value::Point(p), Some(first)) => {
                if (p[0] - first[0]).abs() <= 0.0 || (p[1] - first[1]).abs() <= 0.0 {
                    return Err(
                        "A window needs two corners apart both ways: give another corner."
                            .to_string(),
                    );
                }
                self.change = Some(ViewChange::Window {
                    min: [first[0].min(p[0]), first[1].min(p[1])],
                    max: [first[0].max(p[0]), first[1].max(p[1])],
                });
                Ok(Step::Done)
            }
            (Value::Option(id), None) => {
                self.change = Some(match id.as_str() {
                    "extents" => ViewChange::Extents,
                    "previous" => ViewChange::Previous,
                    "in" => ViewChange::Scale { factor: 2.0 },
                    "out" => ViewChange::Scale { factor: 0.5 },
                    _ => return Err("Zoom has no such option.".to_string()),
                });
                Ok(Step::Done)
            }
            // Enter: ends without a change.
            (Value::Enter, _) => Ok(Step::Done),
            _ => Err("Give a corner of the window.".to_string()),
        }
    }

    fn view(&self) -> Option<ViewChange> {
        self.change.clone()
    }
}

/// The command `pan`: a base point and where it goes.
#[derive(Default)]
pub struct PanCommand {
    base: Option<P2>,
    change: Option<ViewChange>,
}

/// A new run of Pan.
pub fn make_pan() -> Box<dyn Command> {
    Box::<PanCommand>::default()
}

impl Command for PanCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.base {
            None => Request::new(Ask::Point, "Base point"),
            Some(base) => Request::new(Ask::Point, "Second point").base(Some(base)),
        }
    }

    fn take(&mut self, value: Value, _cx: &mut Context<'_>) -> Result<Step, String> {
        match (value, self.base) {
            (Value::Point(p), None) => {
                self.base = Some(p);
                Ok(Step::Next)
            }
            (Value::Point(p), Some(base)) => {
                self.change = Some(ViewChange::Pan {
                    by: [p[0] - base[0], p[1] - base[1]],
                });
                Ok(Step::Done)
            }
            (Value::Enter, _) => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }

    fn view(&self) -> Option<ViewChange> {
        self.change.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CommandLine, Ending, Input, Registry};
    use super::*;
    use crate::entity::EntityKind;

    fn text(t: &str) -> Input {
        Input::Text {
            text: t.to_string(),
            cursor: None,
        }
    }

    /// `Z` and two corners: the window, no undo step, the drawing as it
    /// was.
    #[test]
    fn zoom_gives_a_window() {
        let mut drafting = Drafting::new();
        let model = SpaceId::Model;
        let mut line = CommandLine::new(Registry::standard());
        let r = line.input(&mut drafting, &model, text("z"));
        assert_eq!(r.command.as_deref(), Some("zoom"));
        assert_eq!(r.view, None);
        line.input(&mut drafting, &model, text("10,20"));
        let r = line.input(&mut drafting, &model, Input::Point { at: [0.0, 0.0] });
        assert_eq!(r.ended, Some(Ending::Finished));
        assert_eq!(
            r.view,
            Some(ViewChange::Window {
                min: [0.0, 0.0],
                max: [10.0, 20.0]
            })
        );
        assert!(r.before.is_none());
        assert_eq!(drafting, Drafting::new());
        // The next input has no change of its own.
        let r = line.input(&mut drafting, &model, Input::Cancel);
        assert_eq!(r.view, None);
    }

    /// The options by name or a beginning; Enter ends without a change;
    /// Esc too.
    #[test]
    fn zoom_options() {
        let mut drafting = Drafting::new();
        let model = SpaceId::Model;
        let mut line = CommandLine::new(Registry::standard());
        for (typed, want) in [
            ("e", ViewChange::Extents),
            ("Previous", ViewChange::Previous),
            ("in", ViewChange::Scale { factor: 2.0 }),
            ("o", ViewChange::Scale { factor: 0.5 }),
        ] {
            line.input(&mut drafting, &model, text("zoom"));
            let r = line.input(&mut drafting, &model, text(typed));
            assert_eq!(r.view, Some(want), "{typed}");
            assert_eq!(r.command, None);
        }
        line.input(&mut drafting, &model, text("zoom"));
        let r = line.input(&mut drafting, &model, Input::Enter);
        assert_eq!((r.ended, r.view), (Some(Ending::Finished), None));
        line.input(&mut drafting, &model, text("zoom"));
        line.input(&mut drafting, &model, Input::Point { at: [1.0, 1.0] });
        let r = line.input(&mut drafting, &model, Input::Cancel);
        assert_eq!((r.ended, r.view), (Some(Ending::Cancelled), None));
        // A window of no height is refused; the corner is asked again.
        line.input(&mut drafting, &model, text("zoom"));
        line.input(&mut drafting, &model, Input::Point { at: [1.0, 1.0] });
        let r = line.input(&mut drafting, &model, Input::Point { at: [5.0, 1.0] });
        assert!(r.message.is_some());
        assert_eq!(r.command.as_deref(), Some("zoom"));
    }

    /// `'zoom` and `P` during Line: the view changes, the line goes on and
    /// its undo step holds only its own lines.
    #[test]
    fn zoom_and_pan_run_during_a_line() {
        let mut drafting = Drafting::new();
        let model = SpaceId::Model;
        let mut line = CommandLine::new(Registry::standard());
        line.input(&mut drafting, &model, text("line"));
        line.input(&mut drafting, &model, text("0,0"));
        let r = line.input(&mut drafting, &model, text("'zoom"));
        assert_eq!(r.command.as_deref(), Some("zoom"));
        assert_eq!(r.outer.as_deref(), Some("line"));
        let r = line.input(&mut drafting, &model, text("e"));
        assert_eq!(r.view, Some(ViewChange::Extents));
        assert_eq!(r.command.as_deref(), Some("line"));
        assert!(r.before.is_none());
        let r = line.input(&mut drafting, &model, text("p"));
        assert_eq!(r.command.as_deref(), Some("pan"));
        line.input(&mut drafting, &model, Input::Point { at: [0.0, 0.0] });
        let r = line.input(&mut drafting, &model, Input::Point { at: [3.0, -4.0] });
        assert_eq!(r.view, Some(ViewChange::Pan { by: [3.0, -4.0] }));
        assert_eq!(r.command.as_deref(), Some("line"));
        // The line's next point is after the line's own first one.
        line.input(&mut drafting, &model, text("10,0"));
        let r = line.input(&mut drafting, &model, Input::Enter);
        assert_eq!(r.ended, Some(Ending::Finished));
        let lines: Vec<_> = drafting
            .model
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Line(l) => Some((l.start, l.end)),
                _ => None,
            })
            .collect();
        assert_eq!(lines, [([0.0, 0.0], [10.0, 0.0])]);
        let before = r.before.expect("the line's undo step");
        assert_eq!(before.model.len(), 0);
    }
}
