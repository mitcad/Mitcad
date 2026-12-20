// SPDX-License-Identifier: MIT
//! Edit Spline on the command line (mitcad#5220), driven as a person types
//! and clicks: the fit data's and the control points' options, Join,
//! Method, Undo inside the command and Convert to polyline, the whole
//! command one undo step.

use mitcad_geom2d::geometry::{clamped_uniform_knots, dist};

use super::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::{EntityKind, Line, Spline};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::spline_edit::refit;

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

/// A drawing with a spline through four fit points.
fn drawing() -> (Drafting, Handle) {
    let mut s = Spline {
        fit: vec![[0.0, 0.0], [10.0, 8.0], [20.0, -4.0], [30.0, 5.0]],
        ..Default::default()
    };
    refit(&mut s).unwrap();
    let mut d = Drafting::new();
    let common = d.new_common();
    let h = d
        .add(&SpaceId::Model, common, EntityKind::Spline(s))
        .unwrap();
    (d, h)
}

fn spline(d: &Drafting, h: Handle) -> Spline {
    match &d.model.get(h).expect("the entity").kind {
        EntityKind::Spline(s) => s.clone(),
        other => panic!("no spline: {other:?}"),
    }
}

/// Gives the inputs in order on one command line, each taken without a
/// refusal; the last response.
fn run(line: &mut CommandLine, d: &mut Drafting, inputs: &[Input]) -> Response {
    let mut last = None;
    for input in inputs {
        let r = line.input(d, &SpaceId::Model, input.clone());
        if let Some(message) = &r.message {
            panic!("{input:?} refused: {message}");
        }
        last = Some(r);
    }
    last.unwrap()
}

fn prompt(r: &Response) -> String {
    r.prompt
        .as_ref()
        .map(|p| p.prompt.clone())
        .unwrap_or_default()
}

fn options(r: &Response) -> Vec<String> {
    r.prompt
        .as_ref()
        .map(|p| p.options.iter().map(|o| o.name.clone()).collect())
        .unwrap_or_default()
}

fn select(h: Handle) -> Input {
    Input::Selection { handles: vec![h] }
}

#[test]
fn fit_points_added_moved_and_the_spline_closed_and_converted_as_one_step() {
    let (mut d, h) = drawing();
    let start = d.clone();
    let mut line = CommandLine::new(Registry::standard());
    let r = run(&mut line, &mut d, &[text("spe")]);
    assert_eq!(r.command.as_deref(), Some("splinedit"));
    assert_eq!(prompt(&r), "Select a spline");
    let r = run(&mut line, &mut d, &[select(h)]);
    assert_eq!(prompt(&r), "Spline option");
    assert_eq!(
        options(&r),
        [
            "Close",
            "Join",
            "Fit data",
            "Edit vertex",
            "Method",
            "Convert to polyline",
            "Reverse",
            "Undo",
            "Exit"
        ]
    );
    let r = run(&mut line, &mut d, &[text("f")]);
    assert_eq!(prompt(&r), "Fit data option");
    // Add: after the second fit point, then one more after the new one.
    let r = run(&mut line, &mut d, &[text("a"), text("10,8")]);
    assert_eq!(prompt(&r), "New fit point");
    run(&mut line, &mut d, &[text("15,5"), text("17,1")]);
    assert_eq!(
        spline(&d, h).fit,
        vec![
            [0.0, 0.0],
            [10.0, 8.0],
            [15.0, 5.0],
            [17.0, 1.0],
            [20.0, -4.0],
            [30.0, 5.0]
        ]
    );
    // Enter twice: back to the fit data options.
    let r = run(&mut line, &mut d, &[Input::Enter, Input::Enter]);
    assert_eq!(prompt(&r), "Fit data option");
    // Move: the first fit point, Next to the second, moved.
    let r = run(&mut line, &mut d, &[text("m")]);
    assert_eq!(prompt(&r), "New location of the fit point");
    assert_eq!(r.prompt.as_ref().unwrap().base, Some([0.0, 0.0]));
    run(&mut line, &mut d, &[Input::Enter, text("10,10")]);
    assert_eq!(spline(&d, h).fit[1], [10.0, 10.0]);
    // Select point goes on with the one nearest the point.
    run(&mut line, &mut d, &[text("s"), text("29,4"), text("31,6")]);
    assert_eq!(spline(&d, h).fit[5], [31.0, 6.0]);
    let r = run(&mut line, &mut d, &[text("exit")]);
    assert_eq!(prompt(&r), "Fit data option");
    // Closed from the fit data options, which then offer Open.
    let r = run(&mut line, &mut d, &[text("c")]);
    assert!(spline(&d, h).closed);
    assert!(options(&r).contains(&"Open".to_string()));
    let r = run(&mut line, &mut d, &[Input::Enter]);
    assert_eq!(prompt(&r), "Spline option");
    // Converted to a polyline: the command ends, one undo step.
    let r = run(&mut line, &mut d, &[text("co")]);
    assert_eq!(prompt(&r), "Precision (0 to 99)");
    let r = run(&mut line, &mut d, &[text("2")]);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(r.before.as_ref(), Some(&start), "one undo step");
    let EntityKind::Polyline(p) = &d.model.get(h).unwrap().kind else {
        panic!("no polyline");
    };
    assert!(p.closed);
}

#[test]
fn undo_takes_back_the_last_edit_inside_the_command() {
    let (mut d, h) = drawing();
    let joined = d
        .add(
            &SpaceId::Model,
            d.new_common(),
            EntityKind::Line(Line {
                start: [30.0, 5.0],
                end: [40.0, 5.0],
            }),
        )
        .unwrap();
    let start = d.clone();
    let mut line = CommandLine::new(Registry::standard());
    run(
        &mut line,
        &mut d,
        &[text("splinedit"), select(h), text("r")],
    );
    let reversed = spline(&d, h);
    assert_eq!(reversed.fit[0], [30.0, 5.0]);
    // Join the line, then take it back: the line is there again.
    let r = run(&mut line, &mut d, &[text("j")]);
    assert_eq!(prompt(&r), "Select the objects to join to the spline");
    run(&mut line, &mut d, &[select(joined)]);
    assert!(d.model.get(joined).is_none());
    run(&mut line, &mut d, &[text("u")]);
    assert_eq!(spline(&d, h), reversed);
    assert!(d.model.get(joined).is_some());
    assert_eq!(d.model.handles(), start.model.handles(), "the draw order");
    run(&mut line, &mut d, &[text("u")]);
    assert_eq!(spline(&d, h), spline(&start, h));
    let r = line.input(&mut d, &SpaceId::Model, text("u"));
    assert_eq!(
        r.message.as_deref(),
        Some("Nothing was edited in this command to undo.")
    );
    let r = run(&mut line, &mut d, &[Input::Enter]);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(d, start);
}

#[test]
fn control_points_weighted_moved_and_the_order_raised() {
    let control = vec![
        [0.0, 0.0],
        [5.0, 10.0],
        [12.0, 12.0],
        [18.0, -3.0],
        [26.0, 4.0],
    ];
    let s = Spline {
        degree: 3,
        knots: clamped_uniform_knots(control.len(), 3),
        control,
        ..Default::default()
    };
    let mut d = Drafting::new();
    let h = d
        .add(&SpaceId::Model, d.new_common(), EntityKind::Spline(s))
        .unwrap();
    let mut line = CommandLine::new(Registry::standard());
    let r = run(&mut line, &mut d, &[text("spe"), select(h)]);
    assert!(!options(&r).contains(&"Fit data".to_string()));
    let r = run(&mut line, &mut d, &[text("ed")]);
    assert_eq!(prompt(&r), "Vertex option");
    // Weight: the first point's, Next, the second's.
    let r = run(&mut line, &mut d, &[text("w")]);
    assert_eq!(prompt(&r), "New weight (now 1)");
    run(&mut line, &mut d, &[text("n"), text("3")]);
    assert_eq!(spline(&d, h).weights, vec![1.0, 3.0, 1.0, 1.0, 1.0]);
    let r = run(&mut line, &mut d, &[text("exit")]);
    assert_eq!(prompt(&r), "Vertex option");
    // Move: Previous from the first is the last.
    run(
        &mut line,
        &mut d,
        &[text("m"), text("p"), text("27,5"), text("exit")],
    );
    assert_eq!(spline(&d, h).control[4], [27.0, 5.0]);
    // Elevate order: Enter takes one more.
    let r = run(&mut line, &mut d, &[text("el")]);
    assert_eq!(prompt(&r), "New order");
    run(&mut line, &mut d, &[Input::Enter]);
    assert_eq!(spline(&d, h).degree, 4);
    // Add and Delete.
    let count = spline(&d, h).control.len();
    run(&mut line, &mut d, &[text("a"), text("12,8"), Input::Enter]);
    assert_eq!(spline(&d, h).control.len(), count + 1);
    run(&mut line, &mut d, &[text("d"), text("27,5"), Input::Enter]);
    assert_eq!(spline(&d, h).control.len(), count);
    // Method: Fit gives it fit points, the shape kept.
    let r = run(&mut line, &mut d, &[Input::Enter, text("me")]);
    assert_eq!(prompt(&r), "Spline method");
    let before = spline(&d, h);
    let r = run(&mut line, &mut d, &[text("fit")]);
    let after = spline(&d, h);
    assert!(!after.fit.is_empty());
    assert_eq!(after.control, before.control);
    assert!(options(&r).contains(&"Fit data".to_string()));
    run(&mut line, &mut d, &[text("exit")]);
}

#[test]
fn tangents_and_tolerance_are_asked_with_their_defaults() {
    let (mut d, h) = drawing();
    let mut line = CommandLine::new(Registry::standard());
    run(&mut line, &mut d, &[text("spe"), select(h), text("f")]);
    // T begins Tangents and Tolerance: refused, asked again.
    let r = line.input(&mut d, &SpaceId::Model, text("t"));
    assert!(r.message.is_some());
    assert_eq!(prompt(&r), "Fit data option");
    let r = run(&mut line, &mut d, &[text("ta")]);
    assert_eq!(prompt(&r), "Start tangent");
    assert_eq!(r.prompt.as_ref().unwrap().base, Some([0.0, 0.0]));
    let r = run(&mut line, &mut d, &[Input::Point { at: [0.0, 5.0] }]);
    assert_eq!(prompt(&r), "End tangent");
    run(&mut line, &mut d, &[Input::Enter]);
    let s = spline(&d, h);
    let t = s.start_tangent.unwrap();
    assert!(dist(t, [0.0, 1.0]) < 1e-12, "{t:?}");
    assert_eq!(s.end_tangent, None);
    // Kink at a fit point the spline runs through.
    run(&mut line, &mut d, &[text("k"), text("10,8"), Input::Enter]);
    assert_eq!(spline(&d, h).kinks, vec![1]);
    let r = run(&mut line, &mut d, &[text("to")]);
    assert_eq!(prompt(&r), "Fit tolerance");
    run(&mut line, &mut d, &[text("0.5")]);
    assert_eq!(spline(&d, h).fit_tolerance, 0.5);
    // Purge: back to the spline's options, no fit data left.
    let r = run(&mut line, &mut d, &[text("p")]);
    assert_eq!(prompt(&r), "Spline option");
    assert!(spline(&d, h).fit.is_empty());
}

#[test]
fn a_selection_of_something_else_is_refused_in_words() {
    let (mut d, _) = drawing();
    let other = d
        .add(
            &SpaceId::Model,
            d.new_common(),
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [1.0, 0.0],
            }),
        )
        .unwrap();
    let mut line = CommandLine::new(Registry::standard());
    run(&mut line, &mut d, &[text("spe")]);
    let r = line.input(&mut d, &SpaceId::Model, select(other));
    assert_eq!(r.message.as_deref(), Some("Select a spline."));
    assert_eq!(prompt(&r), "Select a spline");
}
