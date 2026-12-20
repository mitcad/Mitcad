// SPDX-License-Identifier: MIT
//! Tests of Purge, Audit and Overkill through the command line
//! (mitcad#4757): their prompts, options and alias, their reports and
//! notes, and what they change.

use std::sync::Arc;

use super::super::{CommandLine, Ending, Input, Registry, Response};
use super::*;
use crate::entity::{Common, EntityKind, Line};
use crate::handle::Handle;

fn text(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

fn prompt(r: &Response) -> String {
    r.prompt
        .as_ref()
        .map(|p| p.prompt.clone())
        .unwrap_or_default()
}

fn line(d: &mut Drafting, layer: Handle, start: [f64; 2], end: [f64; 2]) -> Handle {
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        EntityKind::Line(Line { start, end }),
    )
    .unwrap()
}

#[test]
fn purge_asks_what_and_which_names_then_reports() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let old = Arc::make_mut(&mut d.tables)
        .add_layer(&mut d.seed, "Old")
        .unwrap();
    let other = Arc::make_mut(&mut d.tables)
        .add_layer(&mut d.seed, "Other")
        .unwrap();
    let mut cl = CommandLine::new(Registry::standard());
    let r = cl.input(&mut d, &model, text("PU"));
    assert_eq!(r.command.as_deref(), Some("purge"));
    assert_eq!(prompt(&r), "Unused entries to purge");
    let r = cl.input(&mut d, &model, text("layers"));
    assert_eq!(prompt(&r), "Names to purge (* for all)");
    let r = cl.input(&mut d, &model, text("ol*"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_some(), "one undo step");
    let report = r.report.as_ref().expect("a report");
    assert_eq!(report.kind, "purge");
    assert_eq!(report.shown("purged"), Some("1"));
    assert_eq!(report.shown("layers"), Some("1"));
    assert_eq!(r.message.as_deref(), Some("Purged 1 unused item."));
    assert!(!d.tables.layers.contains(old) && d.tables.layers.contains(other));

    // All with Enter twice: the rest of what is unused.
    cl.input(&mut d, &model, text("purge"));
    cl.input(&mut d, &model, Input::Enter);
    let r = cl.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(!d.tables.layers.contains(other));
    assert!(r.report.as_ref().unwrap().shown("linetypes").is_some());
}

#[test]
fn purge_of_zero_length_geometry_asks_for_no_names() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let layer = d.tables.current_layer;
    let dot = line(&mut d, layer, [1.0, 1.0], [1.0, 1.0]);
    let mut cl = CommandLine::new(Registry::standard());
    cl.input(&mut d, &model, text("purge"));
    let r = cl.input(&mut d, &model, text("zero"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(!d.model.contains(dot));
    assert_eq!(r.report.as_ref().unwrap().shown("zero_length"), Some("1"));
}

#[test]
fn audit_checks_by_default_and_fixes_when_asked() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let lost = line(&mut d, Handle(0x7777), [0.0, 0.0], [1.0, 0.0]);
    let before = d.clone();
    let mut cl = CommandLine::new(Registry::standard());
    let r = cl.input(&mut d, &model, text("audit"));
    assert_eq!(prompt(&r), "Fix the defects found?");
    let r = cl.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_none(), "the check changes nothing");
    assert_eq!(d, before);
    let report = r.report.as_ref().unwrap();
    assert_eq!(report.shown("missing_layer"), Some("1 found"));
    assert_eq!(
        r.message.as_deref(),
        Some("Audit found 1 defect; nothing was changed.")
    );

    cl.input(&mut d, &model, text("audit"));
    let r = cl.input(&mut d, &model, text("y"));
    assert!(r.before.is_some());
    assert_eq!(
        r.report.as_ref().unwrap().shown("missing_layer"),
        Some("1 fixed")
    );
    assert_eq!(
        d.model.get(lost).unwrap().common.layer,
        d.tables.layers.by_name("0").unwrap().handle
    );
}

#[test]
fn overkill_takes_a_selection_and_its_settings() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let layer = d.tables.current_layer;
    let a = line(&mut d, layer, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, layer, [0.0, 0.0], [10.0, 0.0]);
    let c = line(&mut d, layer, [10.0, 0.0], [20.0, 0.0]);
    let mut cl = CommandLine::new(Registry::standard());
    let r = cl.input(&mut d, &model, text("overkill"));
    assert_eq!(prompt(&r), "Select entities to remove duplicates from");
    let r = cl.input(
        &mut d,
        &model,
        Input::Selection {
            handles: vec![a, b, c],
        },
    );
    assert_eq!(
        prompt(&r),
        "Press Enter to remove the duplicates, or change a setting"
    );
    cl.input(&mut d, &model, text("tolerance"));
    let r = cl.input(&mut d, &model, text("-1"));
    assert!(r.message.is_some(), "a negative tolerance is refused");
    cl.input(&mut d, &model, text("0.01"));
    let r = cl.input(&mut d, &model, text("ignore"));
    assert!(prompt(&r).starts_with("Properties ignored: none."));
    let r = cl.input(&mut d, &model, text("color"));
    assert!(prompt(&r).starts_with("Properties ignored: Color."));
    cl.input(&mut d, &model, Input::Enter);
    let r = cl.input(&mut d, &model, text("end"));
    assert_eq!(prompt(&r), "Combine entities that meet end to end?");
    cl.input(&mut d, &model, text("yes"));
    let r = cl.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    let report = r.report.as_ref().unwrap();
    assert_eq!(report.kind, "overkill");
    assert_eq!(report.shown("duplicates"), Some("1"));
    assert_eq!(report.shown("combined"), Some("1"));
    assert_eq!(report.shown("erased"), Some("2"));
    assert_eq!(d.model.len(), 1);
    assert!(d.model.contains(a));
}
