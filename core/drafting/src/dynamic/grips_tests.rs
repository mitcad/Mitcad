// SPDX-License-Identifier: MIT
//! Tests of a dynamic block reference's own grips (mitcad#5230): where the
//! synthetic door's parameters are grabbed and the values a drag gives,
//! snapped to the block's list.

use super::grips::snapped;
use super::layout::ValueSet;
use super::values_tests::{door, number, placed, text};
use super::*;
use crate::space::SpaceId;

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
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
