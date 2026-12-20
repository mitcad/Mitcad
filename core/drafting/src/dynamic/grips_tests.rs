// SPDX-License-Identifier: MIT
//! Tests of a dynamic block reference's own grips (mitcad#5230): where the
//! synthetic door's parameters are grabbed, the values a drag gives,
//! snapped to the block's list, and Grip Edit dragging the width grip,
//! clicking the flip grip and taking a lookup grip's choice, one undo step
//! each.

use super::grips::snapped;
use super::layout::{ParameterKind, ValueSet};
use super::values_tests::{door, number, placed, shown_lines, text, values_of};
use super::*;
use crate::command::{CommandLine, Ending, Input, Registry, Response};
use crate::space::SpaceId;

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

fn typed(t: &str) -> Input {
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

fn options(r: &Response) -> Vec<String> {
    r.prompt
        .as_ref()
        .map(|p| p.options.iter().map(|o| o.name.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn the_door_s_reference_shows_its_parameters_grips() {
    let mut f = door();
    let r = placed(&mut f);
    let e = f.d.model.get(r).unwrap().clone();
    let grips = dynamic_grips(&f.d, &e);
    let listed: Vec<(&str, GripShape)> = grips
        .iter()
        .map(|g| (g.parameter.as_str(), g.shape))
        .collect();
    // The base point is where the insertion grip is, the alignment has no
    // value and the constraints' values are not set: no grips of theirs.
    assert_eq!(
        listed,
        vec![
            ("Width", GripShape::ArrowPair),
            ("Hinge", GripShape::Arrow),
            ("Visibility State", GripShape::Triangle),
            ("Size", GripShape::ArrowPair),
            ("Sizes", GripShape::Triangle),
        ]
    );
    // Placed by the reference at 100,100.
    assert!(near(grips[0].at, [130.0, 100.0]), "{:?}", grips[0].at);
    assert!(near(grips[0].direction.unwrap(), [1.0, 0.0]));
    assert_eq!(grips[0].label, "Door Size");
    assert_eq!(grips[0].kind, ParameterKind::Linear);
    // The flip's arrow at its label's point, across its line.
    assert!(near(grips[1].at, [115.0, 112.0]), "{:?}", grips[1].at);
    assert!(near(grips[1].direction.unwrap(), [-1.0, 0.0]));
    assert!(near(grips[2].at, [95.0, 115.0]));
    assert!(grips[2].direction.is_none());
    assert!(near(grips[3].at, [130.0, 105.0]));
    assert!(near(grips[4].at, [140.0, 100.0]));
}

#[test]
fn the_grips_follow_the_values_set() {
    let mut f = door();
    let r = placed(&mut f);
    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Width", &number(36.0)).unwrap();
    let e = f.d.model.get(r).unwrap().clone();
    let grips = dynamic_grips(&f.d, &e);
    let width = grips.iter().find(|g| g.parameter == "Width").unwrap();
    assert!(near(width.at, [136.0, 100.0]), "{:?}", width.at);
    // The hinge's line moved by half the change, its label with it.
    let hinge = grips.iter().find(|g| g.parameter == "Hinge").unwrap();
    assert!(near(hinge.at, [118.0, 112.0]), "{:?}", hinge.at);

    set_dynamic_value(&mut f.d, &SpaceId::Model, r, "Hinge", &text("Right")).unwrap();
    let e = f.d.model.get(r).unwrap().clone();
    let grips = dynamic_grips(&f.d, &e);
    let hinge = grips.iter().find(|g| g.parameter == "Hinge").unwrap();
    // Flipped: the arrow points the other way.
    assert!(near(hinge.direction.unwrap(), [1.0, 0.0]));
    assert_eq!(flipped_value(&f.d, &e, hinge), Some(text("Left")));
}

#[test]
fn a_dragged_distance_snaps_to_what_its_parameter_takes() {
    let mut f = door();
    let r = placed(&mut f);
    let e = f.d.model.get(r).unwrap().clone();
    let grips = dynamic_grips(&f.d, &e);
    let width = &grips[0];
    // 35.2 from the base: the nearest listed value, 36; off the line
    // only the distance along it counts.
    assert_eq!(
        grip_value(&f.d, &e, width, [135.2, 104.0]),
        Some(number(36.0))
    );
    assert_eq!(
        grip_value(&f.d, &e, width, [125.0, 100.0]),
        Some(number(24.0))
    );
    let size = &grips[3];
    assert_eq!(
        grip_value(&f.d, &e, size, [137.0, 106.0]),
        Some(DynamicValue::Pair([36.0, 6.0]))
    );
    // A flip's or a lookup's grip gives no distance.
    assert_eq!(grip_value(&f.d, &e, &grips[1], [0.0, 0.0]), None);
    let (rows, current) = grip_choices(&f.d, &e, &grips[4]).unwrap();
    assert_eq!(rows, ["Narrow", "Wide"]);
    assert_eq!(current.as_deref(), Some("Unlisted"));
    let (states, current) = grip_choices(&f.d, &e, &grips[2]).unwrap();
    assert_eq!(states, ["Open", "Closed"]);
    assert_eq!(current.as_deref(), Some("Open"));
}

#[test]
fn a_distance_without_a_list_snaps_to_its_increment_within_its_range() {
    let set = ValueSet {
        flags: 0,
        min: 10.0,
        max: 40.0,
        increment: 5.0,
        list: Vec::new(),
    };
    assert_eq!(snapped(23.0, Some(&set)), Some(25.0));
    assert_eq!(snapped(52.0, Some(&set)), Some(40.0));
    assert_eq!(snapped(3.0, Some(&set)), Some(10.0));
    assert_eq!(snapped(7.5, None), Some(7.5));
    assert_eq!(snapped(-2.0, None), None);
    assert_eq!(snapped(f64::NAN, None), None);
}

#[test]
fn grip_edit_drags_clicks_and_chooses_on_the_door_s_grips() {
    let mut f = door();
    let r = placed(&mut f);
    let model = SpaceId::Model;
    let mut cl = CommandLine::new(Registry::standard());

    // The width grip dragged to 135.2: 36, one undo step.
    cl.selection_mut().set([r]);
    let reply = cl.input(&mut f.d, &model, typed("grip_edit"));
    assert_eq!(prompt(&reply), "Hot grip", "{reply:?}");
    let reply = cl.input(&mut f.d, &model, Input::Point { at: [130.0, 100.0] });
    assert_eq!(prompt(&reply), "Stretch to point");
    let reply = cl.input(&mut f.d, &model, Input::Point { at: [135.2, 100.0] });
    assert_eq!(reply.ended, Some(Ending::Finished), "{:?}", reply.message);
    assert!(reply.before.is_some(), "one undo step");
    assert_eq!(values_of(&f.d, r)["Width"].0, number(36.0));
    assert!(shown_lines(&f.d, r).contains(&[[0.0, 0.0], [36.0, 0.0]]));

    // The flip grip clicked: flipped at once.
    cl.selection_mut().set([r]);
    cl.input(&mut f.d, &model, typed("grip_edit"));
    let reply = cl.input(&mut f.d, &model, Input::Point { at: [118.0, 112.0] });
    assert_eq!(reply.ended, Some(Ending::Finished), "{:?}", reply.message);
    assert!(reply.before.is_some(), "one undo step");
    let values = values_of(&f.d, r);
    assert_eq!(values["Hinge"].0, text("Right"));
    assert_eq!(values["Width"].0, number(36.0));

    // The lookup grip: its rows as options, the one taken sets the width.
    let e = f.d.model.get(r).unwrap().clone();
    let lookup = dynamic_grips(&f.d, &e)
        .into_iter()
        .find(|g| g.parameter == "Sizes")
        .unwrap();
    cl.selection_mut().set([r]);
    cl.input(&mut f.d, &model, typed("grip_edit"));
    let reply = cl.input(&mut f.d, &model, Input::Point { at: lookup.at });
    assert_eq!(prompt(&reply), "Door Sizes");
    assert_eq!(options(&reply), ["Narrow", "Wide"]);
    assert_eq!(
        reply.prompt.as_ref().unwrap().default.as_deref(),
        Some("Wide")
    );
    let reply = cl.input(&mut f.d, &model, typed("narrow"));
    assert_eq!(reply.ended, Some(Ending::Finished), "{:?}", reply.message);
    assert!(reply.before.is_some(), "one undo step");
    let values = values_of(&f.d, r);
    assert_eq!(values["Width"].0, number(24.0));
    assert_eq!(values["Sizes"].0, text("Narrow"));
    assert_eq!(values["Hinge"].0, text("Right"));
}
