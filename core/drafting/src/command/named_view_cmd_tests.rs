// SPDX-License-Identifier: MIT
//! Tests of View (mitcad#5226): the window shown saved, a window by two
//! corners saved, a view restored as a view change (no undo step), a sheet's
//! view restored from the model space, the list, Delete and the names
//! offered.

use super::super::{CommandLine, Ending, Input, Registry};
use super::*;

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn window(center: P2, height: f64, width: f64) -> ViewWindow {
    ViewWindow::new(center, height, width).unwrap()
}

/// `V`, Save and a name: the window shown, one undo step; Restore gives it
/// back as a view change, the drawing as it was.
#[test]
fn the_window_shown_is_saved_and_restored() {
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    let shown = window([50.0, 25.0], 40.0, 80.0);
    line.set_shown(Some(shown));
    let r = line.input(&mut drafting, &model, text("v"));
    assert_eq!(r.command.as_deref(), Some("view"));
    line.input(&mut drafting, &model, text("s"));
    let r = line.input(&mut drafting, &model, text("Front"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_some(), "an undo step");
    let saved = drafting.named_view("Front").unwrap();
    assert!(saved.window.same_as(&shown));
    assert_eq!(saved.paper, None);
    assert_eq!(saved.ucs, None);

    // Restored: the window as a view change, no undo step.
    let before = drafting.clone();
    line.set_shown(Some(window([0.0, 0.0], 1.0, 1.0)));
    line.input(&mut drafting, &model, text("view"));
    let r = line.input(&mut drafting, &model, text("r"));
    assert!(r.message.is_none(), "{:?}", r.message);
    let r = line.input(&mut drafting, &model, text("front"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(
        r.view,
        Some(ViewChange::Restore {
            name: "Front".to_string(),
            paper: None,
            min: [10.0, 5.0],
            max: [90.0, 45.0],
        })
    );
    assert!(r.before.is_none());
    assert_eq!(drafting, before);
}

/// Save is refused where the caller does not say what is shown; Window
/// saves two corners, with the UCS of the place.
#[test]
fn a_window_is_saved_by_its_corners() {
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut drafting, &model, text("view"));
    let r = line.input(&mut drafting, &model, text("save"));
    assert!(r.message.is_some());
    assert_eq!(r.command.as_deref(), Some("view"));
    line.input(&mut drafting, &model, Input::Cancel);

    // A UCS of the model space, saved with the view.
    line.input(&mut drafting, &model, text("ucs"));
    line.input(&mut drafting, &model, text("100,0"));
    line.input(&mut drafting, &model, Input::Enter);
    line.input(&mut drafting, &model, text("v"));
    line.input(&mut drafting, &model, text("w"));
    line.input(&mut drafting, &model, text("Detail"));
    line.input(&mut drafting, &model, text("*0,0"));
    // A window of no height is refused; the corner is asked again.
    let r = line.input(&mut drafting, &model, text("*10,0"));
    assert!(r.message.is_some());
    let r = line.input(&mut drafting, &model, text("*20,10"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let v = drafting.named_view("Detail").unwrap();
    assert!(v.window.same_as(&window([10.0, 5.0], 10.0, 20.0)), "{v:?}");
    let ucs = v.ucs.unwrap();
    assert!((ucs.origin[0] - 100.0).abs() < 1e-9 && ucs.origin[1].abs() < 1e-9);
}

/// A sheet's view restored from the model space names its sheet; a model
/// space view saved on a sheet is the sheet's.
#[test]
fn a_sheets_view_is_restored_from_the_model_space() {
    let mut drafting = Drafting::new();
    let paper = SpaceId::Paper("*Paper_Space".to_string());
    drafting
        .papers
        .entry("*Paper_Space".to_string())
        .or_default();
    let model = SpaceId::Model;
    let mut line = CommandLine::new(Registry::standard());
    line.set_shown(Some(window([210.0, 148.5], 297.0, 420.0)));
    line.input(&mut drafting, &paper, text("v"));
    line.input(&mut drafting, &paper, text("s"));
    let r = line.input(&mut drafting, &paper, text("Sheet"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(
        drafting.named_view("Sheet").unwrap().paper.as_deref(),
        Some("*Paper_Space")
    );
    line.input(&mut drafting, &model, text("v"));
    line.input(&mut drafting, &model, text("r"));
    let r = line.input(&mut drafting, &model, text("Sheet"));
    match r.view {
        Some(ViewChange::Restore {
            paper, min, max, ..
        }) => {
            assert_eq!(paper.as_deref(), Some("*Paper_Space"));
            assert_eq!((min, max), ([0.0, 0.0], [420.0, 297.0]));
        }
        other => panic!("{other:?}"),
    }
}

/// The names are offered at Restore and Delete; `?` lists the views;
/// Delete removes one; an unknown name is refused; Enter ends.
#[test]
fn views_are_listed_offered_and_deleted() {
    let mut drafting = Drafting::new();
    let model = SpaceId::Model;
    drafting
        .save_named_view("Plan", None, window([0.0, 0.0], 10.0, 20.0), 0.0, None)
        .unwrap();
    drafting
        .save_named_view("Elevation", None, window([5.0, 5.0], 2.0, 4.0), 0.0, None)
        .unwrap();
    let mut line = CommandLine::new(Registry::standard());
    line.input(&mut drafting, &model, text("view"));
    let r = line.input(&mut drafting, &model, text("?"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let report = r.report.unwrap();
    assert_eq!(report.kind, "views");
    let titles: Vec<&str> = report.groups.iter().map(|g| g.title.as_str()).collect();
    assert!(titles.contains(&"Plan") && titles.contains(&"Elevation"));
    let plan = report.groups.iter().find(|g| g.title == "Plan").unwrap();
    assert!(plan.rows.iter().any(|r| r.key == "height"));

    line.input(&mut drafting, &model, text("view"));
    let r = line.input(&mut drafting, &model, text("d"));
    let prompt = r.prompt.unwrap();
    let offered: Vec<&str> = prompt.options.iter().map(|o| o.name.as_str()).collect();
    assert!(offered.contains(&"Plan") && offered.contains(&"Elevation"));
    let r = line.input(&mut drafting, &model, text("Nothing"));
    assert!(r.message.is_some());
    let r = line.input(&mut drafting, &model, text("plan"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(drafting.named_view("Plan").is_none());
    assert!(drafting.named_view("Elevation").is_some());

    // Enter at the option and at a name: nothing changes.
    let before = drafting.clone();
    line.input(&mut drafting, &model, text("view"));
    let r = line.input(&mut drafting, &model, Input::Enter);
    assert_eq!((r.ended, r.view), (Some(Ending::Finished), None));
    line.input(&mut drafting, &model, text("view"));
    line.input(&mut drafting, &model, text("restore"));
    let r = line.input(&mut drafting, &model, Input::Enter);
    assert_eq!((r.ended, r.view), (Some(Ending::Finished), None));
    assert_eq!(drafting, before);
}
