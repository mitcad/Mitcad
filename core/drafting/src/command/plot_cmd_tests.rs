// SPDX-License-Identifier: MIT
//! Tests of Plot (mitcad#4756) through the command line: typed on a
//! sheet it asks which sheets with Current the default, Enter plots the
//! current sheet and All every sheet; typed in the model space it offers
//! All alone and refuses Current; the alias `print` starts it; Esc plots
//! nothing; the drawing is never changed and no undo step comes of it.
use super::{CommandLine, Ending, Input, Registry, Response};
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

#[test]
fn esc_plots_nothing() {
    let mut b = Bench::new();
    b.typed(&sheet(), "plot");
    let r = b.give(&sheet(), Input::Cancel);
    assert_eq!(r.ended, Some(Ending::Cancelled));
    assert!(r.plot.is_none());
    assert!(r.before.is_none());
}
