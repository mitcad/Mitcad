// SPDX-License-Identifier: MIT
//! What the calculation refuses, in words.

use mitcad_pump::{Casing, Control, Liquid, Pump, solve};

use crate::support::pump_a;

fn refused(change: impl Fn(&mut Pump)) -> String {
    let mut pump = pump_a(1.0, 1000.0);
    pump.casing = None;
    change(&mut pump);
    solve(&pump, &Control::none())
        .expect_err("refused")
        .to_string()
}

#[test]
fn each_refusal_says_what_is_wrong() {
    for (text, change) in [
        (
            "the impeller has 2 blades; the calculation holds for 3 to 12",
            (|p| p.impeller.blades = 2) as fn(&mut Pump),
        ),
        (
            "the blades lean forward at the outlet (120°); the calculation holds for blades that lean back",
            |p| p.impeller.outlet.angle = 120f64.to_radians(),
        ),
        (
            "the blade angle at the inlet is 4°; the calculation holds from 8° to 80°",
            |p| p.impeller.inlet.angle = 4f64.to_radians(),
        ),
        (
            "the blades are so thick that they close the channels between them",
            |p| p.impeller.inlet.thickness = 0.015,
        ),
        ("the outlet width must be positive", |p| {
            p.impeller.outlet.width = 0.0
        }),
        ("the hub must be smaller than the suction opening", |p| {
            p.impeller.hub_diameter = 0.07
        }),
        (
            "the liquid's viscosity is 400 mm²/s; the calculation holds up to 255 mm²/s",
            |p| {
                p.liquid = Liquid {
                    density: 900.0,
                    viscosity: 400e-6,
                }
            },
        ),
        ("the rotation speed must be positive", |p| p.omega = 0.0),
        ("the ring gap must be positive", |p| p.front_ring.gap = 0.0),
        ("the ring must be smaller than the impeller", |p| {
            p.front_ring.diameter = 0.3
        }),
        ("the roughness is over a tenth of the outlet's width", |p| {
            p.roughness = 0.001
        }),
    ] {
        assert_eq!(refused(change), text);
    }
}

#[test]
fn a_gap_that_lets_everything_back_gives_no_head() {
    let text = refused(|p| {
        p.front_ring.gap = 2e-3;
        p.rear_ring = Some(p.front_ring);
    });
    assert_eq!(
        text,
        "at 2950 rpm this impeller gives no head: the losses are larger than the head its blades give"
    );
}

#[test]
fn an_impeller_of_another_kind_is_told_by_its_specific_speed() {
    // Wide for its diameter: a mixed-flow wheel's numbers.
    let text = refused(|p| {
        p.impeller.inlet.diameter = 0.12;
        p.impeller.inlet.width = 0.06;
        p.impeller.inlet.angle = 28f64.to_radians();
        p.impeller.outlet.width = 0.05;
        p.impeller.eye_diameter = 0.13;
        p.front_ring.diameter = 0.14;
        p.rear_ring = Some(p.front_ring);
    });
    assert!(
        text.starts_with("the impeller's specific speed is 107;"),
        "{text}"
    );
}

#[test]
fn a_throat_far_from_a_suiting_one_is_told_as_the_cause() {
    // A tenth of the suiting throat of 396 mm²: the best point is then no
    // radial pump's any more, though nothing is wrong with the impeller.
    let text = refused(|p| p.casing = Some(Casing::around(&p.impeller, 39.6e-6)));
    assert_eq!(
        text,
        "the casing's throat area of 40 mm² is far from the 396 mm² that suits this impeller: check that it is the volute's smallest section"
    );
}
