// SPDX-License-Identifier: MIT
//! Tests of CopyClip, CopyBase and PasteClip through the command line
//! (mitcad#4750): within a drawing, into another drawing through the
//! command line's clipboard, and from a clip the caller sets.

use super::super::{CommandLine, Ending, Input, Registry};
use super::*;
use crate::entity::{Common, EntityKind, Line};
use crate::handle::Handle;

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn pick(handles: &[Handle]) -> Input {
    Input::Selection {
        handles: handles.to_vec(),
    }
}

fn add_line(d: &mut Drafting, a: P2, b: P2) -> Handle {
    let layer = d.tables.current_layer;
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Line(Line { start: a, end: b }),
    )
    .unwrap()
}

fn lines(d: &Drafting) -> Vec<(P2, P2)> {
    d.model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some((l.start, l.end)),
            _ => None,
        })
        .collect()
}

#[test]
fn copy_base_and_paste_clip_copy_within_and_between_drawings() {
    let model = SpaceId::Model;
    let mut first = Drafting::new();
    let a = add_line(&mut first, [10.0, 10.0], [20.0, 10.0]);
    let mut line = CommandLine::new(Registry::standard());
    assert!(line.clipboard().is_none());

    let r = line.input(&mut first, &model, text("copybase"));
    assert_eq!(r.prompt.as_ref().unwrap().prompt, "Base point");
    line.input(&mut first, &model, text("10,10"));
    let r = line.input(&mut first, &model, pick(&[a]));
    assert_eq!(r.ended, Some(Ending::Finished));
    let clip = r.clipboard.expect("the clip in the response");
    assert_eq!(clip.base, [10.0, 10.0]);
    assert_eq!(clip.entities.len(), 1);
    assert!(r.before.is_none(), "a copy changes no drawing");
    assert!(line.clipboard().is_some());

    // Into the same drawing.
    line.input(&mut first, &model, text("pasteclip"));
    let r = line.input(&mut first, &model, text("100,0"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_some(), "one undo step");
    assert_eq!(lines(&first)[1], ([100.0, 0.0], [110.0, 0.0]));

    // Into another drawing: the same command line keeps the clipboard.
    let mut second = Drafting::new();
    line.input(&mut second, &model, text("PASTECLIP"));
    line.input(&mut second, &model, text("0,0"));
    assert_eq!(lines(&second), vec![([0.0, 0.0], [10.0, 0.0])]);
}

#[test]
fn copy_clip_takes_the_lower_left_corner_as_its_base_point() {
    let model = SpaceId::Model;
    let mut d = Drafting::new();
    let a = add_line(&mut d, [5.0, 7.0], [20.0, 30.0]);
    let b = add_line(&mut d, [3.0, 40.0], [8.0, 9.0]);
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, text("copyclip"));
    // Enter with nothing selected is refused.
    let r = line.input(&mut d, &model, Input::Enter);
    assert!(r.message.is_some());
    let r = line.input(&mut d, &model, pick(&[a, b]));
    let clip = r.clipboard.expect("the clip");
    assert_eq!(clip.base, [3.0, 7.0]);
    assert_eq!(clip.entities.len(), 2);
}

#[test]
fn paste_clip_refuses_an_empty_clipboard_and_takes_one_set_by_the_caller() {
    let model = SpaceId::Model;
    let mut d = Drafting::new();
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut d, &model, text("pasteclip"));
    let r = line.input(&mut d, &model, text("0,0"));
    assert!(r.message.unwrap().contains("clipboard"));
    line.input(&mut d, &model, Input::Cancel);

    // A clip from another design, as the app gives it.
    let mut other = Drafting::new();
    let h = add_line(&mut other, [0.0, 0.0], [0.0, 5.0]);
    let clip = crate::clipboard::copy(&other, &model, &[h], [0.0, 0.0]).unwrap();
    line.set_clipboard(Some(Arc::new(clip)));
    line.input(&mut d, &model, text("pasteclip"));
    let r = line.input(&mut d, &model, text("1,1"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(lines(&d), vec![([1.0, 1.0], [1.0, 6.0])]);
}
