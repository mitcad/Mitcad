// SPDX-License-Identifier: MIT
//! Tests of Grip Edit and the command line's selection (mitcad#4739):
//! noun-verb and verb-noun, ALL, P, W and C at a selection prompt, the hot
//! grip's modes with typed values, Esc, and locked layers.

use super::super::{CommandLine, Ending, Input, Registry, Response};
use super::*;
use crate::entity::{EntityKind, Line};
use crate::layers::LayerEdit;

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn toward(t: &str, cursor: P2) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: Some(cursor),
    }
}

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

/// A drawing with the lines (0,0)-(10,0) and (0,5)-(10,5).
fn drawing() -> (Drafting, Handle, Handle) {
    let mut d = Drafting::new();
    let common = d.new_common();
    let a = d
        .add(
            &SpaceId::Model,
            common.clone(),
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            }),
        )
        .unwrap();
    let b = d
        .add(
            &SpaceId::Model,
            common,
            EntityKind::Line(Line {
                start: [0.0, 5.0],
                end: [10.0, 5.0],
            }),
        )
        .unwrap();
    (d, a, b)
}

fn ends(d: &Drafting, h: Handle) -> (P2, P2) {
    match &d.model.get(h).expect("the line").kind {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {other:?}"),
    }
}

fn prompt(r: &Response) -> String {
    r.prompt
        .as_ref()
        .map(|p| p.prompt.clone())
        .unwrap_or_default()
}

#[test]
fn a_grip_stretched_by_a_typed_distance_noun_verb() {
    let (mut d, a, _) = drawing();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([a]);
    // The selection is taken at once.
    let r = line.input(&mut d, &model, text("grip_edit"));
    assert_eq!(prompt(&r), "Hot grip", "{r:?}");
    let r = line.input(&mut d, &model, Input::Point { at: [10.0, 0.0] });
    assert_eq!(prompt(&r), "Stretch to point");
    assert_eq!(r.prompt.as_ref().unwrap().base, Some([10.0, 0.0]));
    // 5 towards the pointer, to the right of the grip.
    let r = line.input(&mut d, &model, toward("5", [30.0, 0.0]));
    assert_eq!(r.ended, Some(Ending::Finished), "{r:?}");
    assert!(r.before.is_some(), "one undo step");
    let (s, e) = ends(&d, a);
    assert!(near(s, [0.0, 0.0]) && near(e, [15.0, 0.0]), "{s:?} {e:?}");
    // The selection stays after a grip edit, and is the previous one.
    assert_eq!(line.selection().handles(), &[a]);
    assert_eq!(line.selection().previous(), &[a]);
}

#[test]
fn enter_and_the_options_switch_the_hot_grip_s_mode() {
    let (mut d, a, b) = drawing();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([a, b]);
    line.input(&mut d, &model, text("grip_edit"));
    line.input(&mut d, &model, Input::Point { at: [0.0, 0.0] });
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(prompt(&r), "Move to point");
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(prompt(&r), "Rotation angle");
    // Typed 90 (degrees): both lines turn about the grip.
    let r = line.input(&mut d, &model, text("90"));
    assert_eq!(r.ended, Some(Ending::Finished), "{r:?}");
    let (s, e) = ends(&d, a);
    assert!(near(s, [0.0, 0.0]) && near(e, [0.0, 10.0]), "{s:?} {e:?}");
    let (s, e) = ends(&d, b);
    assert!(near(s, [-5.0, 0.0]) && near(e, [-5.0, 10.0]), "{s:?} {e:?}");

    // Scale by an option and a typed factor.
    line.input(&mut d, &model, text("grip_edit"));
    line.input(&mut d, &model, Input::Point { at: [0.0, 0.0] });
    let r = line.input(&mut d, &model, text("scale"));
    assert_eq!(prompt(&r), "Scale factor");
    line.input(&mut d, &model, text("2"));
    let (_, e) = ends(&d, a);
    assert!(near(e, [0.0, 20.0]), "{e:?}");

    // Mirror in the x axis through the grip.
    line.input(&mut d, &model, text("grip_edit"));
    line.input(&mut d, &model, Input::Point { at: [0.0, 0.0] });
    let r = line.input(
        &mut d,
        &model,
        Input::Option {
            id: "mirror".into(),
        },
    );
    assert_eq!(prompt(&r), "Second point of the mirror line");
    line.input(&mut d, &model, text("10,0"));
    let (_, e) = ends(&d, a);
    assert!(near(e, [0.0, -20.0]), "{e:?}");
}

/// The hot grip's Move is Move's transform: both lines go by the grip's
/// move, as grips' own transform moved them.
#[test]
fn the_hot_grip_moves_the_selection_as_move_does() {
    let (mut d, a, b) = drawing();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([a, b]);
    line.input(&mut d, &model, text("grip_edit"));
    line.input(&mut d, &model, Input::Point { at: [10.0, 0.0] });
    let r = line.input(&mut d, &model, text("move"));
    assert_eq!(prompt(&r), "Move to point");
    let r = line.input(&mut d, &model, Input::Point { at: [12.0, 3.0] });
    assert_eq!(r.ended, Some(Ending::Finished), "{r:?}");
    assert!(r.before.is_some(), "one undo step");
    let (s, e) = ends(&d, a);
    assert!(near(s, [2.0, 3.0]) && near(e, [12.0, 3.0]), "{s:?} {e:?}");
    let (s, e) = ends(&d, b);
    assert!(near(s, [2.0, 8.0]) && near(e, [12.0, 8.0]), "{s:?} {e:?}");
}

#[test]
fn a_point_off_the_grips_is_refused() {
    let (mut d, a, _) = drawing();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([a]);
    line.input(&mut d, &model, text("grip_edit"));
    let r = line.input(&mut d, &model, Input::Point { at: [3.0, 0.0] });
    assert!(r.message.is_some(), "{r:?}");
    assert_eq!(prompt(&r), "Hot grip");
}

#[test]
fn verb_noun_gathers_by_all_window_crossing_and_previous() {
    let (mut d, a, b) = drawing();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, text("grip_edit"));
    assert_eq!(prompt(&r), "Select objects");
    // A window around the lower line only.
    let r = line.input(&mut d, &model, text("w"));
    assert_eq!(prompt(&r), "First corner of the window");
    line.input(&mut d, &model, text("-1,-1"));
    let r = line.input(&mut d, &model, text("11,1"));
    assert_eq!(prompt(&r), "Select objects");
    assert_eq!(r.prompt.as_ref().unwrap().selected, 1);
    assert_eq!(line.selection().handles(), &[a]);
    // A crossing touching the upper line's middle.
    line.input(&mut d, &model, text("c"));
    line.input(&mut d, &model, text("6,6"));
    line.input(&mut d, &model, text("4,4"));
    assert_eq!(line.selection().handles(), &[a, b]);
    // Enter gives the selection: the command goes on.
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(prompt(&r), "Hot grip", "{r:?}");
    line.input(&mut d, &model, Input::Cancel);

    // Esc with nothing running clears the selection; P is the previous
    // one (not Pan), ALL every entity.
    line.input(&mut d, &model, Input::Cancel);
    assert!(line.selection().is_empty());
    line.input(&mut d, &model, text("grip_edit"));
    let r = line.input(&mut d, &model, text("p"));
    assert_eq!(r.command.as_deref(), Some("grip_edit"));
    assert_eq!(line.selection().handles(), &[a, b]);
    line.input(&mut d, &model, Input::Cancel);
    line.input(&mut d, &model, Input::Cancel);
    line.input(&mut d, &model, text("grip_edit"));
    line.input(&mut d, &model, text("all"));
    assert_eq!(line.selection().len(), 2);
}

#[test]
fn a_command_without_a_selection_step_clears_the_selection() {
    let (mut d, a, _) = drawing();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.selection_mut().set([a]);
    // A transparent view command keeps it.
    line.input(&mut d, &model, text("zoom"));
    line.input(&mut d, &model, Input::Cancel);
    assert_eq!(line.selection().handles(), &[a]);
    line.input(&mut d, &model, text("line"));
    assert!(line.selection().is_empty());
}

#[test]
fn entities_on_a_locked_layer_are_not_edited() {
    let (mut d, a, _) = drawing();
    let layer = d.tables.current_layer;
    d.tables_mut()
        .edit_layer(
            layer,
            &LayerEdit {
                locked: Some(true),
                ..LayerEdit::default()
            },
        )
        .unwrap();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let r = line.input(&mut d, &model, text("grip_edit"));
    assert_eq!(prompt(&r), "Select objects");
    let r = line.input(&mut d, &model, Input::Selection { handles: vec![a] });
    assert!(r.message.is_some(), "{r:?}");
    assert_eq!(prompt(&r), "Select objects");
}
