// SPDX-License-Identifier: MIT
//! A fan's values held against each other without a kernel: what each kind
//! begins with, the gap round the rotor, and the combinations that make no
//! fan, each refused by its own words.

use super::start::{Asked, start};
use super::*;

fn fan(kind: FanKind) -> FanDef<f64> {
    let asked: Asked = serde_json::from_value(serde_json::json!({ "kind": kind })).unwrap();
    start(&asked).unwrap().definition
}

/// What is said about `kind`'s fan after `change`.
#[track_caller]
fn refused(kind: FanKind, change: impl Fn(&mut FanDef<f64>), words: &str) {
    let mut def = fan(kind);
    change(&mut def);
    let said = def
        .check_parts()
        .and_then(|()| Plan::new(&def).map(|_| ()))
        .expect_err(words);
    assert!(said.contains(words), "{said:?} does not say {words:?}");
}

#[test]
fn the_opening_keeps_its_gap_when_the_diameter_changes() {
    let mut def = fan(FanKind::Ducted);
    for diameter in [70.0, 72.5] {
        def.diameter = diameter;
        let Standing::Duct(duct) = Plan::new(&def).unwrap().standing else {
            panic!("no duct");
        };
        let gap = duct.duct - 0.5 * diameter;
        assert!((gap - def.tip_gap.unwrap()).abs() < 1e-12, "{gap}");
    }
}

#[test]
fn what_makes_no_fan_is_refused_in_words() {
    use FanKind::{Axial, Blower, Ducted};
    let bore = |def: &mut FanDef<f64>| def.bore.as_mut().unwrap().diameter = 90.0;
    refused(Axial, bore, "the bore is too large for the hub");
    refused(Blower, bore, "the bore is too large for the hub");
    refused(
        Axial,
        |def| def.tip_gap = Some(0.0),
        "tip gap must be greater than zero",
    );
    refused(
        Axial,
        |def| def.diameter = 130.0,
        "do not fit into the frame",
    );
    refused(
        Axial,
        |def| def.mount.as_mut().unwrap().thickness = 9.0,
        "the rotor touches its housing",
    );
    refused(Axial, |def| def.count = 60.0, "run into each other");
    refused(
        Axial,
        |def| def.frame.as_mut().unwrap().hole_spacing = Some(118.0),
        "run out of its corners",
    );
    refused(
        Ducted,
        |def| def.duct.as_mut().unwrap().wall = 0.0,
        "wall must be greater than zero",
    );
    refused(
        Ducted,
        |def| def.stator.as_mut().unwrap().motor_diameter = Some(40.0),
        "the motor does not fit",
    );
    refused(
        Ducted,
        |def| def.nozzle.as_mut().unwrap().length = 40.0,
        "too short behind",
    );
    refused(Blower, |def| def.count = 60.0, "run into each other");
    refused(
        Blower,
        |def| def.scroll.as_mut().unwrap().growth = 1.0,
        "closes on itself",
    );
    refused(
        Blower,
        |def| def.scroll.as_mut().unwrap().outlet_width = 15.0,
        "touches its housing",
    );
    refused(
        Blower,
        |def| def.tip_gap = Some(1.0),
        "no such part: a tip gap",
    );
    refused(
        Axial,
        |def| def.leave_out = vec![FanPart::Rotor, FanPart::Housing],
        "every body of the fan is left out",
    );
}

#[test]
fn a_kept_definition_reads_back_as_it_was_written() {
    for kind in [FanKind::Axial, FanKind::Ducted, FanKind::Blower] {
        let def = fan(kind);
        let text = serde_json::to_string(&def).unwrap();
        assert_eq!(serde_json::from_str::<FanDef<f64>>(&text).unwrap(), def);
    }
}
