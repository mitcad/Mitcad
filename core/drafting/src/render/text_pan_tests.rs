// SPDX-License-Identifier: MIT
//! Tests of a long multiline text panned (mitcad#5321): a text of a
//! thousand paragraphs (a numbered list with tabs to a right and a decimal
//! stop and a stacked fraction in each) is laid out once for every view of
//! it until it changes, and a view's tile holds the runs its window shows,
//! not the whole text's.

use std::collections::HashSet;

use super::super::{ViewSpec, ViewTiles, render_view};
use crate::entity::{Common, EntityKind, MText};
use crate::handle::Handle;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::text::layouts_made;

/// The text's height; its top left corner is at the origin, its lines go
/// down from there.
const HEIGHT: f64 = 2.5;

/// A thousand paragraphs, each a numbered list item (its marker, a tab to
/// the indent at 10, its text), tabs to a right stop
/// at 45 and a decimal one at 60, and a stacked fraction; `tag` makes the
/// text this test's own (the kept layouts are the process's).
fn long_text(tag: &str) -> String {
    let items: Vec<String> = (1..=1000)
        .map(|n| format!("{n}.^I{tag} {n}^I{n}^I{n}.25 \\S1/2;"))
        .collect();
    format!("\\pxi-10,l10,t10,r45,d60;{}", items.join("\\P"))
}

fn note(text: String, style: Handle) -> MText {
    MText {
        at: [0.0, 0.0],
        height: HEIGHT,
        width: 80.0,
        style,
        text,
        ..Default::default()
    }
}

fn add_note(d: &mut Drafting, tag: &str) -> Handle {
    let style = d.tables.current_text_style;
    let layer = d.tables.current_layer;
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::MText(note(long_text(tag), style)),
    )
    .unwrap()
}

fn view(d: &Drafting, window: Rect) -> ViewTiles {
    let spec = ViewSpec {
        window,
        pixel: 0.05,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    render_view(d, &SpaceId::Model, &spec, &HashSet::new(), &|_| false).unwrap()
}

/// The text runs of a view, with where their baselines start.
fn runs(v: &ViewTiles) -> Vec<[f64; 2]> {
    v.tiles
        .iter()
        .flat_map(|t| &t.groups)
        .flat_map(|g| &g.texts)
        .map(|r| r.at)
        .collect()
}

/// Views of the text's first lines, then panned down it, each past the
/// window the view before held: the runs each shows.
fn pan_down(d: &Drafting) -> Vec<usize> {
    (0..8)
        .map(|step| {
            let top = -150.0 * f64::from(step);
            runs(&view(d, Rect::new([-20.0, top - 120.0], [100.0, top]))).len()
        })
        .collect()
}

/// The text is laid out once for its first view and every pan after it,
/// and once again after an edit of it, not per view.
#[test]
fn a_long_text_is_laid_out_once_per_change() {
    let before = layouts_made();
    let mut d = Drafting::new();
    let handle = add_note(&mut d, "pan-once");
    let shown = pan_down(&d);
    assert!(
        shown.iter().all(|n| *n > 0),
        "every view shows the text: {shown:?}"
    );
    assert_eq!(layouts_made() - before, 1, "laid out once for its views");
    // An edit of the text: laid out once more for the views after it.
    let edited = d.space_mut(&SpaceId::Model).unwrap().modify(handle, |e| {
        if let EntityKind::MText(m) = &mut e.kind {
            m.text = long_text("pan-edited");
        }
    });
    assert!(edited);
    let shown = pan_down(&d);
    assert!(
        shown.iter().all(|n| *n > 0),
        "every view shows the text: {shown:?}"
    );
    assert_eq!(
        layouts_made() - before,
        2,
        "laid out once more after the edit"
    );
}

/// A view of the text's first lines holds their runs only; the whole text's
/// view holds every paragraph's.
#[test]
fn a_long_texts_tile_holds_what_its_window_shows() {
    let mut d = Drafting::new();
    add_note(&mut d, "pan-window");
    let whole = runs(&view(&d, Rect::new([-100.0, -20_000.0], [200.0, 100.0])));
    assert!(
        whole.len() > 3000,
        "every paragraph's runs: {}",
        whole.len()
    );
    let top = runs(&view(&d, Rect::new([-20.0, -120.0], [100.0, 0.0])));
    assert!(!top.is_empty());
    assert!(
        top.len() * 10 < whole.len(),
        "the window's runs only: {} of {}",
        top.len(),
        whole.len()
    );
    // Each within its height and slant of the window.
    let reach = 3.0 * HEIGHT;
    assert!(
        top.iter().all(|at| at[1] > -120.0 - reach && at[1] < reach),
        "a run outside the window: {top:?}"
    );
}
