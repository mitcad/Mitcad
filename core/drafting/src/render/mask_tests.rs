// SPDX-License-Identifier: MIT
//! Tests of a multiline text's background mask and stacks as the renderer
//! draws them (mitcad#5222).

use std::collections::HashSet;

use super::super::{ViewSpec, ViewTiles, render_view};
use crate::entity::{Color, Common, EntityKind, Line, MText};
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::text::frame::Mask;

fn spec() -> ViewSpec {
    ViewSpec {
        window: Rect::new([-50.0, -50.0], [150.0, 150.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    }
}

fn render(d: &Drafting) -> ViewTiles {
    render_view(d, &SpaceId::Model, &spec(), &HashSet::new(), &|_| false).unwrap()
}

fn add(d: &mut Drafting, kind: EntityKind) {
    let layer = d.tables.current_layer;
    d.add(&SpaceId::Model, Common::on(layer), kind).unwrap();
}

fn note(text: &str, mask: Option<Mask>, style: crate::handle::Handle) -> MText {
    MText {
        at: [0.0, 10.0],
        height: 2.0,
        width: 30.0,
        style,
        text: text.to_string(),
        mask: mask.map(Box::new),
        ..Default::default()
    }
}

/// A masked text over a line: the line's group comes first, the mask
/// (a wipeout of the view's background) and the text in a group after it,
/// so the mask is painted over the line and the text over the mask; a line
/// drawn after the text is painted over both.
#[test]
fn a_mask_is_painted_over_what_lies_beneath() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    add(
        &mut d,
        EntityKind::Line(Line {
            start: [-10.0, 9.0],
            end: [40.0, 9.0],
        }),
    );
    add(
        &mut d,
        EntityKind::MText(note("Masked", Some(Mask::default()), style)),
    );
    add(
        &mut d,
        EntityKind::Line(Line {
            start: [-10.0, 5.0],
            end: [40.0, 5.0],
        }),
    );
    let v = render(&d);
    let groups: Vec<_> = v.tiles.iter().flat_map(|t| t.groups.iter()).collect();
    let line = groups
        .iter()
        .position(|g| !g.lines.is_empty() && g.wipeouts.is_empty() && g.texts.is_empty())
        .expect("the line's group");
    let mask = groups
        .iter()
        .position(|g| !g.wipeouts.is_empty())
        .expect("the mask's group");
    assert!(line < mask, "the line is painted before the mask");
    assert!(!groups[mask].texts.is_empty(), "the text over its mask");
    let after = groups
        .iter()
        .rposition(|g| !g.lines.is_empty() && g.wipeouts.is_empty())
        .expect("the later line's group");
    assert!(after > mask, "a later line over the mask");
    // The mask reaches half a height past the text's box (factor 1.5):
    // its left side at x = -1.
    let ring = &groups[mask].wipeouts[0];
    let left = ring.iter().step_by(2).copied().fold(f64::MAX, f64::min);
    assert!((left + 1.0).abs() < 1e-9, "{left}");
}

/// A mask of a color of its own is a fill of that color, before the text.
#[test]
fn a_colored_mask_is_a_fill_of_its_color() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    let mask = Mask {
        color: Some(Color::Index(1)),
        offset: 1.0,
        frame: false,
    };
    add(&mut d, EntityKind::MText(note("Red", Some(mask), style)));
    let v = render(&d);
    let groups: Vec<_> = v.tiles.iter().flat_map(|t| t.groups.iter()).collect();
    let fill = groups
        .iter()
        .position(|g| g.color.as_deref() == Some("#ff0000") && !g.fills.is_empty())
        .expect("the red fill");
    let text = groups
        .iter()
        .position(|g| !g.texts.is_empty())
        .expect("the text");
    assert!(fill <= text);
    assert!(groups.iter().all(|g| g.wipeouts.is_empty()));
}

/// A stacked fraction is two smaller runs and a bar; a diagonal one a
/// slash; a tolerance no line.
#[test]
fn stacks_are_drawn_with_their_bars() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    add(&mut d, EntityKind::MText(note("\\S1/2;", None, style)));
    let v = render(&d);
    let groups: Vec<_> = v.tiles.iter().flat_map(|t| t.groups.iter()).collect();
    let runs: Vec<_> = groups.iter().flat_map(|g| g.texts.iter()).collect();
    let shown: Vec<&str> = runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(shown, ["1", "2"]);
    assert!((runs[0].height - 1.4).abs() < 1e-9);
    assert!(runs[0].at[1] > runs[1].at[1]);
    let lines: usize = groups.iter().map(|g| g.lines.len()).sum();
    assert_eq!(lines, 1, "the bar");

    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    add(
        &mut d,
        EntityKind::MText(note("\\S+0.1^-0.2;", None, style)),
    );
    let v = render(&d);
    let lines: usize = v
        .tiles
        .iter()
        .flat_map(|t| t.groups.iter())
        .map(|g| g.lines.len())
        .sum();
    assert_eq!(lines, 0, "a tolerance has no bar");
}
