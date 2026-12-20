// SPDX-License-Identifier: MIT
//! Tests of Plot (mitcad#4756) through the command line: typed on a
//! sheet it asks which sheets with Current the default, Enter plots the
//! current sheet and All every sheet; typed in the model space it offers
//! All alone and refuses Current; the alias `print` starts it; Esc plots
//! nothing; the drawing is never changed and no undo step comes of it.

use super::{CommandLine, Ending, Input, PlotRequest, PlotScope, Registry, Response};
use crate::space::{Drafting, SpaceId};
use crate::store::Store;

fn sheet() -> SpaceId {
    SpaceId::Paper("S1".to_string())
}

struct Bench {
    d: Drafting,
    cl: CommandLine,
}

impl Bench {
    fn new() -> Bench {
        let mut d = Drafting::new();
        d.papers.insert("S1".to_string(), Store::new());
        Bench {
            d,
            cl: CommandLine::new(Registry::standard()),
        }
    }

    fn give(&mut self, space: &SpaceId, input: Input) -> Response {
        self.cl.input(&mut self.d, space, input)
    }

    fn typed(&mut self, space: &SpaceId, text: &str) -> Response {
        self.give(
            space,
            Input::Text {
                text: text.to_string(),
                cursor: None,
            },
        )
    }
}

fn option_ids(r: &Response) -> Vec<String> {
    r.prompt
        .as_ref()
        .map(|p| p.options.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn on_a_sheet_enter_plots_the_current_sheet() {
    let mut b = Bench::new();
    let before = b.d.clone();
    let r = b.typed(&sheet(), "plot");
    assert_eq!(r.command.as_deref(), Some("plot"));
    let prompt = r.prompt.as_ref().expect("a prompt");
    assert_eq!(prompt.prompt, "Sheets to plot");
    assert_eq!(option_ids(&r), ["current", "all"]);
    assert_eq!(prompt.default.as_deref(), Some("Current"));
    assert!(r.plot.is_none(), "nothing plotted before the choice");
    let r = b.give(&sheet(), Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(
        r.plot,
        Some(PlotRequest {
            scope: PlotScope::Current
        })
    );
    assert!(r.before.is_none(), "a plot is no undo step");
    assert_eq!(b.d, before, "a plot changes no drawing");
    // The request goes with the one response.
    let r = b.cl.state(&b.d);
    assert!(r.plot.is_none());
}

#[test]
fn all_typed_on_a_sheet_plots_every_sheet() {
    let mut b = Bench::new();
    b.typed(&sheet(), "plot");
    let r = b.typed(&sheet(), "a");
    assert!(r.message.is_none(), "{r:?}");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.plot.map(|p| p.scope), Some(PlotScope::All));
}

#[test]
fn print_is_its_alias() {
    let mut b = Bench::new();
    let r = b.typed(&sheet(), "print");
    assert_eq!(r.command.as_deref(), Some("plot"));
    let r = b.typed(&sheet(), "current");
    assert_eq!(r.plot.map(|p| p.scope), Some(PlotScope::Current));
}

#[test]
fn in_the_model_space_all_alone_is_offered() {
    let mut b = Bench::new();
    let r = b.typed(&SpaceId::Model, "plot");
    assert_eq!(option_ids(&r), ["all"]);
    assert_eq!(
        r.prompt.as_ref().and_then(|p| p.default.as_deref()),
        Some("All")
    );
    // Current is no option here: refused, and the same step asked again.
    let r = b.typed(&SpaceId::Model, "current");
    assert!(r.message.is_some(), "{r:?}");
    assert!(r.plot.is_none());
    assert_eq!(r.command.as_deref(), Some("plot"));
    let r = b.give(&SpaceId::Model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.plot.map(|p| p.scope), Some(PlotScope::All));
}

#[test]
fn esc_plots_nothing() {
    let mut b = Bench::new();
    b.typed(&sheet(), "plot");
    let r = b.give(&sheet(), Input::Cancel);
    assert_eq!(r.ended, Some(Ending::Cancelled));
    assert!(r.plot.is_none());
    assert!(r.before.is_none());
}

#[test]
fn the_request_is_written_as_the_app_reads_it() {
    let request = PlotRequest {
        scope: PlotScope::Current,
    };
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({"scope": "current"})
    );
    let request = PlotRequest {
        scope: PlotScope::All,
    };
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({"scope": "all"})
    );
}
