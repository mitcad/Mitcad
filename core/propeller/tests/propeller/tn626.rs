// SPDX-License-Identifier: MIT
//! Rotors measured standing still with their own section's measured data:
//! Knight and Hefner, "Static Thrust Analysis of the Lifting Airscrew",
//! NACA Technical Note 626 (1937), tables I to V, read from the pages'
//! pictures. Two to five untwisted blades, 5 ft in diameter, 2 in wide,
//! NACA 0015, 960 revolutions per minute. The thrust and torque
//! coefficients are by `½ρ(ΩR)²πR²` (and `R`).

use std::f64::consts::PI;

use mitcad_propeller::{Control, Operation};

use super::support::{air, rotor, rpm, table};

/// Table V at a Reynolds number of 242,000: degrees, lift, drag.
const SECTION: &[(f64, f64, f64)] = &[
    (-11.90, -0.939, 0.0710),
    (-10.90, -0.948, 0.0413),
    (-9.95, -0.915, 0.0350),
    (-8.10, -0.821, 0.0265),
    (-6.40, -0.693, 0.0205),
    (-4.75, -0.501, 0.0165),
    (-3.10, -0.302, 0.0136),
    (-1.45, -0.138, 0.0102),
    (0.25, 0.026, 0.0113),
    (1.95, 0.185, 0.0113),
    (3.65, 0.351, 0.0131),
    (5.30, 0.534, 0.0172),
    (6.95, 0.711, 0.0222),
    (8.70, 0.830, 0.0284),
    (10.60, 0.899, 0.0383),
    (11.55, 0.906, 0.0504),
    (12.65, 0.873, 0.0911),
];

/// Tables I to IV: blades, pitch in degrees, thrust and torque coefficient.
const ROTORS: &[(usize, f64, f64, f64)] = &[
    (2, 6.0, 0.00442, 0.000316),
    (2, 8.0, 0.00650, 0.000494),
    (2, 10.0, 0.00847, 0.000691),
    (2, 12.0, 0.00990, 0.000878),
    (3, 6.0, 0.00548, 0.000474),
    (3, 8.0, 0.00833, 0.000735),
    (3, 10.0, 0.01125, 0.001048),
    (3, 12.0, 0.01370, 0.001357),
    (4, 6.0, 0.00645, 0.000620),
    (4, 8.0, 0.00981, 0.000920),
    (4, 10.0, 0.01382, 0.001395),
    (4, 12.0, 0.01745, 0.00191),
    (5, 6.0, 0.00694, 0.000680),
    (5, 8.0, 0.01103, 0.001086),
    (5, 10.0, 0.01548, 0.001635),
    (5, 12.0, 0.0200, 0.00228),
];

#[test]
fn thrust_and_torque_standing_still_are_met() {
    let radius = 0.762;
    let operation = Operation {
        speed: 0.0,
        rotation: rpm(960.0),
        air: air(),
    };
    let size =
        0.5 * operation.air.density * (operation.rotation * radius).powi(2) * PI * radius * radius;
    for &(blades, pitch, ct, cq) in ROTORS {
        let section = table(242_000.0, SECTION, 12.0);
        let twist = pitch.to_radians();
        let made = rotor(blades, 0.127, radius, |_| 0.0508, |_| twist, section).without_hub_loss();
        let found = made
            .performance(&operation, &Control::none())
            .expect("a performance");
        let thrust = 100.0 * (found.thrust / size / ct - 1.0);
        let torque = 100.0 * (found.torque / (size * radius) / cq - 1.0);
        println!("{blades} blades at {pitch}°: thrust {thrust:+.1} %, torque {torque:+.1} %");
        assert!(thrust.abs() < 10.0, "{blades} at {pitch}°: thrust {thrust}");
        assert!(torque.abs() < 12.0, "{blades} at {pitch}°: torque {torque}");
    }
}
