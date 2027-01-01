// SPDX-License-Identifier: MIT
//! The method against closed solutions and against a second formulation of
//! the same physics.

use std::f64::consts::PI;

use mitcad_airfoil::{Outline, estimate};
use mitcad_propeller::station::Ring;
use mitcad_propeller::{Control, Operation, sweep};

use super::support::{air, plain, rotor, rpm, table};

/// The actuator disk is the least power a thrust costs (Glauert, "Airplane
/// Propellers", 1935): `P = T^1.5/√(2ρA)` standing, the efficiency
/// `2/(1 + √(1 + T/(½ρV²A)))` in flight. Many slender blades almost without
/// drag come close and never below it: 30, the most a rotor takes. (Computed
/// apart: 0.909 of the ideal standing, 0.977 and 0.968 in flight.)
#[test]
fn many_blades_without_drag_come_close_to_the_actuator_disk() {
    let rows: Vec<(f64, f64, f64)> = (-7..=7)
        .map(|i| {
            let degrees = 5.0 * f64::from(i);
            (degrees, 2.0 * PI * degrees.to_radians(), 1e-6)
        })
        .collect();
    let (hub, radius, rotation, air) = (0.05, 1.0, 60.0, air());
    let area = PI * (radius * radius - hub * hub);
    for speed in [0.0, 20.0, 40.0] {
        let pitch = if speed == 0.0 {
            0.35
        } else {
            1.25 * speed / rotation
        };
        let made = rotor(30, hub, radius, |_| 0.02, |r| (pitch / r).atan(), {
            table(1e5, &rows, 50.0)
        })
        .without_hub_loss();
        let operation = Operation {
            speed,
            rotation,
            air,
        };
        let found = made
            .performance(&operation, &Control::none())
            .expect("a performance");
        let pushed = found.thrust / (0.5 * air.density * area);
        let ratio = if speed == 0.0 {
            // The least power by the power.
            found.thrust.powf(1.5) / (2.0 * air.density * area).sqrt() / found.power
        } else {
            let ideal = 2.0 / (1.0 + (1.0 + pushed / (speed * speed)).sqrt());
            found.efficiency.expect("in flight") / ideal
        };
        println!("{speed} m/s: {ratio:.3} of the ideal");
        assert!(ratio > 0.82 && ratio < 1.0, "{speed}: {ratio}");
    }
}

/// The vortex form of Drela (MIT, 2006, equations 17
/// to 32), its angle ψ found by bisection: the same physics from the
/// circulation instead of the momentum, with the tip loss by the wake's
/// pitch at the tip.
#[test]
fn a_second_formulation_agrees() {
    let polar = estimate::estimate(&Outline::naca4(0.04, 0.4, 0.12), 8.0).expect("data");
    let (tip, hub, blades, chord, air) = (0.127, 0.02, 2, 0.02, air());
    let rotation = rpm(6000.0);
    for speed in [0.0, 6.0, 10.0, 14.0] {
        let (mut here, mut there) = ([0.0; 2], [0.0; 2]);
        for i in 0..50 {
            let radius = hub + (tip - hub) * (f64::from(i) + 0.5) / 50.0;
            let ring = Ring {
                speed,
                rotation,
                radius,
                hub_radius: hub,
                tip_radius: tip,
                blades,
                chord,
                twist: (0.15 / (2.0 * PI * radius)).atan(),
                hub_loss: false,
            };
            let reynolds = air.reynolds(ring.undisturbed(), chord);
            // The attached lift equal to the lift: no delayed stall.
            let section = |attack: f64| {
                let mut read = polar.at(attack, reynolds);
                read.attached_lift = read.cl;
                read
            };
            let flow = ring.solve(&section).expect("a flow");
            let push = flow.speed * flow.speed;
            here[0] += push * flow.axial;
            here[1] += push * flow.tangential * radius;
            // Drela's residual rises with ψ from the undisturbed flow.
            let (across, along) = (speed, rotation * radius);
            let whole = across.hypot(along);
            let b = blades as f64;
            let state = |psi: f64| {
                let axial = 0.5 * across + 0.5 * whole * psi.sin();
                let around = 0.5 * along + 0.5 * whole * psi.cos();
                let wake = radius / tip * axial / around;
                let f = 0.5 * b * (1.0 - radius / tip) / wake.max(1e-9);
                let loss = 2.0 / PI * (-f).exp().acos();
                let root = (1.0 + (4.0 * wake * tip / (PI * b * radius)).powi(2)).sqrt();
                let circulation = (along - around) * 4.0 * PI * radius / b * loss * root;
                let read = section(ring.twist - axial.atan2(around));
                let w = axial.hypot(around);
                (circulation - 0.5 * w * chord * read.cl, axial, around, read)
            };
            let (mut low, mut high) = (across.atan2(along), 0.5 * PI);
            for _ in 0..60 {
                let middle = 0.5 * (low + high);
                if state(middle).0 < 0.0 {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            let (_, axial, around, read) = state(0.5 * (low + high));
            let w = axial.hypot(around);
            there[0] += w * (read.cl * around - read.cd * axial);
            there[1] += w * (read.cl * axial + read.cd * around) * radius;
        }
        for (name, a, b) in [("thrust", here[0], there[0]), ("torque", here[1], there[1])] {
            println!("{speed} m/s {name}: {:+.2} %", 100.0 * (a / b - 1.0));
            assert!((a / b - 1.0).abs() < 0.03, "{speed} m/s {name}: {a} {b}");
        }
    }
}

/// Every ring has a solution whatever the blade: wide or slender, standing
/// or in fast air, also pitched backward while the air is slow.
#[test]
fn every_ring_has_a_flow() {
    let polar = estimate::estimate(&Outline::naca4(0.03, 0.4, 0.1), 6.0).expect("data");
    let mut count = 0;
    for twist in (-60..=85).step_by(5) {
        for speed in [0.0, 1e-3, 1.0, 10.0, 60.0, 300.0] {
            if twist < 0 && speed > 1.0 {
                continue;
            }
            for share in [0.16, 0.4, 0.75, 0.98, 0.9999] {
                for chord in [1e-3, 0.02, 0.2] {
                    let ring = Ring {
                        speed,
                        rotation: 500.0,
                        radius: 0.1 * share,
                        hub_radius: 0.015,
                        tip_radius: 0.1,
                        blades: 3,
                        chord,
                        twist: f64::from(twist).to_radians(),
                        hub_loss: true,
                    };
                    let flow = ring.solve(&|attack| polar.at(attack, 1e5));
                    let flow = flow.unwrap_or_else(|| panic!("no flow: {ring:?}"));
                    assert!(flow.speed.is_finite() && flow.speed >= 0.0, "{ring:?}");
                    // The equation holds where the flow is.
                    let solidity = 3.0 * chord / (2.0 * PI * ring.radius);
                    let (s, c) = flow.inflow.sin_cos();
                    let loss = ring.losses(flow.inflow);
                    let m = 4.0 * loss * s.abs();
                    let turning = ring.rotation * ring.radius;
                    // Air braked by more than 0.4 of its speed, still coming
                    // on: the thrust is that of Buhl's relation.
                    let taken = 1.0 - flow.speed * s / speed;
                    if flow.outside && s > 0.0 && flow.axial < 0.0 {
                        let push = -solidity * flow.axial * (flow.speed / speed).powi(2);
                        let told = 8.0 / 9.0
                            + (4.0 * loss - 40.0 / 9.0) * taken
                            + (50.0 / 9.0 - 4.0 * loss) * taken * taken;
                        assert!((push / told - 1.0).abs() < 1e-4, "{push} {told}: {ring:?}");
                        count += 1;
                        continue;
                    }
                    let rest = turning * (m * s - solidity * flow.axial)
                        - speed * (m * c + solidity * flow.tangential);
                    let size = (turning + speed) * (1.0 + solidity);
                    assert!(rest.abs() < 1e-6 * size, "{rest} of {size}: {ring:?}");
                    count += 1;
                }
            }
        }
    }
    println!("{count} rings");
}

#[test]
fn the_curves_run_from_standing_to_the_end_of_the_thrust() {
    let made = plain();
    let curves = sweep(&made, rpm(6000.0), air(), &Control::none()).expect("curves");
    let end = curves.end.expect("an end");
    // The thrust ends a little past the speed the pitch alone would give:
    // the camber still lifts there.
    let by_pitch = 0.15 * 100.0;
    assert!(end > by_pitch && end < 1.6 * by_pitch, "{end}");
    let first = curves.points[0];
    assert!(first.speed == 0.0 && first.efficiency.is_none() && first.thrust > 0.0);
    let last = curves.points[curves.points.len() - 1];
    assert!(last.braking && last.speed > end && last.thrust < 0.0);
    // The thrust falls with the speed once the blades are not stalled.
    let falling = curves.points.iter().skip(5).collect::<Vec<_>>();
    assert!(falling.windows(2).all(|w| w[1].thrust < w[0].thrust));
    // Coefficients and efficiency belong together.
    for point in curves.points.iter().filter(|p| !p.braking) {
        if let Some(efficiency) = point.efficiency {
            let same = point.advance_ratio * point.ct / point.cp;
            assert!((efficiency - same).abs() < 1e-9 && efficiency < 1.0);
        }
    }
}

/// Past the end of the thrust the propeller goes on braking, from the last
/// point's values without a step down to a propeller that stands.
#[test]
fn the_braking_goes_on_from_the_curves_end() {
    let curves = sweep(&plain(), rpm(6000.0), air(), &Control::none()).expect("curves");
    let last = curves.points[curves.points.len() - 1];
    let first = curves.braking.first().expect("a braking propeller");
    let stands = curves.braking.last().expect("a braking propeller");
    assert!(first.advance_ratio > last.advance_ratio && stands.advance_ratio > 900.0);
    let mut before = last.ct / (1.0 + last.advance_ratio.powi(2));
    for row in &curves.braking {
        assert!(row.thrust < 0.0, "{row:?}");
        assert!((row.thrust - before).abs() < 0.02, "{row:?} after {before}");
        before = row.thrust;
    }
    // The wind drives the blades: something has to hold them.
    assert!(stands.torque < 0.0, "{stands:?}");
}

/// E. P. Hartman, "Negative Thrust and Torque Characteristics of an
/// Adjustable-Pitch Metal Propeller", NACA Report 464 (1934), the table
/// "Drag of locked, free-wheeling, and idling propeller": 53.0 lb at 75
/// m.p.h. for a locked propeller of 9 ft set at 17° at 75 % of the radius,
/// a drag area of 0.045 of the diameter squared. The report does not give its
/// blades' widths; here they are a usual metal propeller's, so 20 % is let.
#[test]
fn a_stopped_propeller_brakes_as_measured() {
    let (diameter, speed) = (9.0 * 0.3048_f64, 75.0 * 0.44704_f64);
    let radius = 0.5 * diameter;
    let section = estimate::estimate(&Outline::naca4(0.03, 0.4, 0.10), 6.0).expect("data");
    let widths = [(0.2, 0.060), (0.5, 0.075), (0.75, 0.065), (1.0, 0.040)];
    let chord = |r: f64| {
        let at = r / radius;
        let next = widths.partition_point(|w| w.0 < at).clamp(1, 3);
        let ((a, from), (b, to)) = (widths[next - 1], widths[next]);
        diameter * (from + (to - from) * (at - a) / (b - a))
    };
    let pitch = 0.75 * radius * 17.0_f64.to_radians().tan();
    let made = rotor(
        2,
        0.2 * radius,
        radius,
        chord,
        |r| (pitch / r).atan(),
        section,
    );
    let curves = sweep(&made, rpm(1000.0), air(), &Control::none()).expect("curves");
    let stands = curves.braking.last().expect("a braking propeller");
    let drag = -stands.thrust * air().density * speed.powi(2) * diameter.powi(2);
    let measured = 53.0 * 4.448_221_6;
    println!("{drag:.0} N, measured {measured:.0} N");
    assert!((drag / measured - 1.0).abs() < 0.20, "{drag} {measured}");
}
