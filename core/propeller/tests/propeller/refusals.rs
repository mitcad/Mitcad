// SPDX-License-Identifier: MIT
//! What is not calculated is refused in words, and a cancel stops.

use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;

use mitcad_airfoil::{Outline, estimate};
use mitcad_propeller::{Control, Operation, PropellerError, Rotor, sweep};

use super::support::{air, plain, rotor, rpm};

fn why(result: Result<impl std::fmt::Debug, PropellerError>) -> String {
    match result {
        Err(PropellerError::Refused(why)) => why,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn fast_tips_and_wrong_values_are_refused() {
    let made = plain();
    let at = |speed: f64, turns: f64| {
        let operation = Operation {
            speed,
            rotation: rpm(turns),
            air: air(),
        };
        made.performance(&operation, &Control::none())
    };
    // 254 mm at 20,000 rpm: 266 m/s, Mach 0.78.
    let fast = why(at(0.0, 20_000.0));
    assert!(fast.contains("0.78 times the speed of sound"), "{fast}");
    assert!(why(at(0.0, 0.0)).contains("rotation speed"));
    assert!(why(at(-1.0, 6000.0)).contains("flight speed"));
    let empty = Rotor::new(2, 0.01, 0.1, Vec::new(), Vec::new());
    assert!(why(empty).contains("stations"));
}

#[test]
fn blades_without_pitch_give_no_thrust() {
    let section = estimate::estimate(&Outline::naca4(0.0, 0.4, 0.12), 6.0).expect("data");
    let flat = rotor(2, 0.02, 0.127, |_| 0.02, |_| -5.0 * PI / 180.0, section);
    let found = why(sweep(&flat, rpm(6000.0), air(), &Control::none()));
    assert!(found.contains("no thrust standing still"), "{found}");
}

#[test]
fn a_cancel_stops_the_curves() {
    let flag = AtomicBool::new(true);
    let control = Control::none().with_cancel(&flag);
    let stopped = sweep(&plain(), rpm(6000.0), air(), &control);
    assert_eq!(stopped, Err(PropellerError::Cancelled));
}
