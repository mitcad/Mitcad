// SPDX-License-Identifier: MIT
//! Rotors in a duct (mitcad#8138) against measured fans. The numbers were read
//! off the reports' figures and tables, whose names stand at each fan; the
//! crate's README has the deviations, and these tests hold them.
//!
//! If you change the method: the ranges here are wider than the deviations
//! that are written down, so these tests can pass while those figures have
//! become untrue. Compare the lines that the tests print (the output of
//! `core.fan`) with these places, and change the figures that differ:
//! - core/propeller/README.md, "In a duct";
//! - core/pump/README.md, "A fan's wheel in air", for the blowers, whose tests
//!   are core/pump/tests/pump/blowers.rs;
//! - `LIMITS` in core/model/src/simulation/fan.rs, and with it its messages in
//!   app/framework/ModelMessageTemplates.cpp, which is generated;
//! - docs/user-guide/simulation.md, "Fan studies: pressure, flow and thrust".

use std::f64::consts::PI;

use mitcad_airfoil::outline::{PLACES, place};
use mitcad_airfoil::{Air, Outline, estimate};
use mitcad_propeller::{
    Control, Duct, DuctedRotor, Operation, PropellerError, Rotor, Station, TipRing, Vanes,
};

use super::support::rpm;

const INCH: f64 = 0.0254;
const FOOT: f64 = 0.3048;

fn air() -> Air {
    Air {
        density: 1.2,
        viscosity: 1.8e-5,
        sound: 343.0,
    }
}

/// Between rows of (place, value).
fn between(rows: &[(f64, f64)], x: f64) -> f64 {
    let i = rows
        .partition_point(|row| row.0 < x)
        .clamp(1, rows.len() - 1);
    let (a, b) = (rows[i - 1], rows[i]);
    a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
}

/// A section of a NACA mean line `a = 1` for a design lift and a thickness.
fn naca65(lift: f64, thickness: f64) -> Outline {
    let plain = Outline::naca4(0.0, 0.4, thickness);
    let line = |x: f64| {
        let part = |v: f64| if v > 0.0 { v * v.ln() } else { 0.0 };
        -lift / (4.0 * PI) * (part(1.0 - x) + part(x))
    };
    loop_of(|i| {
        let (x, half) = (place(i), plain.upper()[i]);
        (line(x) + half, line(x) - half)
    })
}

/// A section from its upper and lower side by [`place`].
fn loop_of(sides: impl Fn(usize) -> (f64, f64)) -> Outline {
    let above = (0..PLACES).rev().map(|i| [place(i), sides(i).0]);
    let below = (1..PLACES).map(|i| [place(i), sides(i).1]);
    let points: Vec<[f64; 2]> = above.chain(below).collect();
    Outline::on_chord(&points, [0.0, 0.0], [1.0, 0.0]).expect("a section")
}

/// A rotor from (radius, chord, twist, section) at some radii.
fn rotor(blades: usize, hub: f64, tip: f64, at: impl Fn(f64) -> (f64, f64, Outline)) -> Rotor {
    const STATIONS: usize = 13;
    let (mut stations, mut sections) = (Vec::new(), Vec::new());
    for i in 0..STATIONS {
        let radius = hub + (tip - hub) * i as f64 / (STATIONS - 1) as f64;
        let (chord, twist, outline) = at(radius);
        sections.push(estimate::estimate(&outline, 5.0).expect("section data"));
        stations.push(Station {
            radius,
            chord,
            twist,
            section: i,
        });
    }
    Rotor::new(blades, hub, tip, stations, sections).expect("a rotor")
}

fn open_duct(radius: f64, hub: f64) -> Duct {
    Duct {
        radius,
        ring: None,
        vanes: None,
        inlet: 0.03,
        outlet: PI * (radius * radius - hub * hub),
    }
}

/// Bell, "Test of a Single-Stage Axial-Flow Fan", NACA Report 729 (1942):
/// 24 blades of R.A.F. 6 with 12 %, 21 in. The blade angle at 7.5 in.
fn bell(degrees: f64) -> Rotor {
    // The report's figure 5, by the chord of 2 in.
    let upper = [
        (0.0, 0.0),
        (0.025, 0.04925),
        (0.05, 0.071),
        (0.1, 0.09475),
        (0.2, 0.114),
        (0.3, 0.12),
        (0.4, 0.11925),
        (0.5, 0.114),
        (0.6, 0.1045),
        (0.7, 0.08875),
        (0.8, 0.06725),
        (0.9, 0.042),
        (1.0, 0.0),
    ];
    let section = loop_of(|i| (between(&upper, place(i)), 0.0));
    rotor(24, 7.24 * INCH, 10.5 * INCH, |radius| {
        let twist = degrees - 2.0 * (radius / INCH - 7.5);
        (2.0 * INCH, twist.to_radians(), section.clone())
    })
}

/// (blade angle, (Q/(nD³), Δp/(ρn²D²)), (Q/(nD³), torque/(ρn²D⁵))): figures 24
/// and 25, the rotor alone, unstalled, down to half of the highest pressure.
type Measured = (f64, &'static [(f64, f64)], &'static [(f64, f64)]);
const BELL: [Measured; 5] = [
    (
        15.0,
        &[(0.16, 1.46), (0.2, 1.16), (0.234, 0.8)],
        &[(0.15, 0.056), (0.2, 0.055), (0.235, 0.045)],
    ),
    (
        20.0,
        &[
            (0.2, 1.58),
            (0.25, 1.5),
            (0.27, 1.41),
            (0.3, 1.2),
            (0.32, 0.95),
        ],
        &[(0.25, 0.081), (0.3, 0.076), (0.325, 0.064)],
    ),
    (
        25.0,
        &[
            (0.29, 1.62),
            (0.32, 1.55),
            (0.35, 1.42),
            (0.38, 1.24),
            (0.4, 1.08),
            (0.42, 0.86),
        ],
        &[
            (0.32, 0.108),
            (0.35, 0.107),
            (0.38, 0.099),
            (0.4, 0.092),
            (0.425, 0.078),
        ],
    ),
    (
        30.0,
        &[
            (0.36, 1.83),
            (0.4, 1.76),
            (0.44, 1.58),
            (0.48, 1.32),
            (0.5, 1.17),
            (0.52, 0.95),
        ],
        &[
            (0.36, 0.143),
            (0.4, 0.145),
            (0.44, 0.139),
            (0.48, 0.128),
            (0.5, 0.118),
            (0.52, 0.105),
        ],
    ),
    (
        35.0,
        &[
            (0.4, 1.95),
            (0.44, 1.91),
            (0.5, 1.76),
            (0.54, 1.58),
            (0.57, 1.38),
            (0.6, 1.16),
        ],
        &[
            (0.4, 0.175),
            (0.44, 0.18),
            (0.5, 0.176),
            (0.54, 0.166),
            (0.57, 0.156),
            (0.6, 0.142),
        ],
    ),
];

#[test]
fn an_axial_rotor_of_24_blades_is_met() {
    let (turns, size) = (60.0, 21.0 * INCH);
    let duct = open_duct(21.0625 / 2.0 * INCH, 7.24 * INCH);
    for (degrees, pressures, torques) in BELL {
        let made = bell(degrees);
        let fan = DuctedRotor::new(&made, duct).expect("a fan");
        let at = |flow: f64| {
            fan.rotor_at(
                flow * turns * size.powi(3),
                rpm(3600.0),
                &air(),
                &Control::none(),
            )
            .expect("a flow")
        };
        let density = air().density;
        for &(flow, measured) in pressures {
            let found = at(flow).rise / (density * (turns * size).powi(2));
            let off = found / measured - 1.0;
            println!("{degrees}° at {flow}: pressure {found:.2}, measured {measured} ({off:+.2})");
            assert!((-0.08..0.18).contains(&off));
        }
        for &(flow, measured) in torques {
            let found = at(flow).torque / (density * turns.powi(2) * size.powi(5));
            let off = found / measured - 1.0;
            println!("{degrees}° at {flow}: torque {found:.3}, measured {measured} ({off:+.2})");
            assert!((-0.07..0.14).contains(&off));
        }
    }
}

/// Nouri, Ravelet, Bakir, Sarraf and Rey, "Design and Experimental Validation
/// of a Ducted Counter-rotating Axial-flow Fans System", J. Fluids Eng. 134
/// (2012), tables II and III: each rotor measured alone in a duct of 380 mm.
/// The rows: radius in mm, chord in mm, the chord's angle to the axis,
/// design lift; the thickness in mm.
fn nouri(blades: usize, rows: [[f64; 4]; 3], thickness: f64) -> Rotor {
    let column = |k: usize| rows.map(|row| (row[0], row[k]));
    rotor(blades, 0.055, 0.1875, |radius| {
        let at = |k: usize| between(&column(k), 1000.0 * radius);
        let chord = at(1);
        (
            chord / 1000.0,
            (90.0 - at(2)).to_radians(),
            naca65(at(3), thickness / chord),
        )
    })
}

/// The static pressure and the power at the measured nominal flow.
fn alone(made: &Rotor, flow: f64, turns: f64) -> (f64, f64) {
    let pipe = PI * 0.19 * 0.19;
    let duct = Duct {
        inlet: 0.0,
        outlet: pipe,
        ..open_duct(0.19, 0.055)
    };
    let fan = DuctedRotor::new(made, duct).expect("a fan");
    let point = fan
        .at_flow(flow / 3600.0, rpm(turns), &air(), &Control::none())
        .expect("a flow");
    (point.pressure, point.power)
}

#[test]
fn two_axial_rotors_of_a_test_rig_are_met_as_the_readme_says() {
    let front = nouri(
        11,
        [
            [55.0, 40.3, 23.0, 2.6],
            [121.25, 58.0, 57.0, 1.2],
            [187.5, 75.7, 69.0, 0.7],
        ],
        4.5,
    );
    let (pressure, power) = alone(&front, 3636.0, 2000.0);
    println!("front: {pressure:.1} Pa, measured 157; {power:.1} W, measured 343");
    assert!((0.10..0.27).contains(&(pressure / 157.0 - 1.0)));
    assert!((power / 343.0 - 1.0).abs() < 0.06);
    // The table prints 73° at the hub; 53° goes on evenly inward.
    for (hub, pressures, powers) in [
        (73.0, -0.45..-0.2, -0.36..-0.18),
        (53.0, -0.04..0.16, -0.1..0.1),
    ] {
        let rear = nouri(
            7,
            [
                [55.0, 58.8, hub, 0.3],
                [121.25, 72.9, 65.0, 0.5],
                [187.5, 87.1, 75.0, 0.4],
            ],
            6.0,
        );
        let (pressure, power) = alone(&rear, 2520.0, 1800.0);
        println!("rear, {hub}°: {pressure:.1} Pa, measured 88; {power:.1} W, measured 113");
        assert!(pressures.contains(&(pressure / 88.0 - 1.0)));
        assert!(powers.contains(&(power / 113.0 - 1.0)));
    }
}

/// Mort, "Performance Characteristics of a 4-Foot-Diameter Ducted Fan at Zero
/// Angle of Attack for Several Fan Blade Angles", NASA TN D-3122 (1965):
/// figure 3's blade, turned to an angle at its tip.
fn mort(degrees: f64) -> Rotor {
    let radius = 24.0 * INCH;
    let chord = [
        (0.332, 3.75),
        (0.4, 3.73),
        (0.5, 3.65),
        (0.6, 3.47),
        (0.7, 3.18),
        (0.8, 2.83),
        (0.9, 2.5),
        (1.0, 2.2),
    ];
    let angle = [
        (0.332, 43.0),
        (0.4, 38.0),
        (0.5, 31.0),
        (0.6, 25.0),
        (0.7, 20.0),
        (0.8, 16.0),
        (0.9, 12.7),
        (1.0, 10.2),
    ];
    let thick = [
        (0.332, 0.187),
        (0.4, 0.154),
        (0.5, 0.12),
        (0.6, 0.099),
        (0.7, 0.084),
        (0.8, 0.073),
        (0.9, 0.063),
        (1.0, 0.056),
    ];
    let lift = [
        (0.332, 0.26),
        (0.4, 0.222),
        (0.5, 0.19),
        (0.6, 0.172),
        (0.7, 0.16),
        (0.8, 0.143),
        (0.9, 0.127),
        (1.0, 0.11),
    ];
    rotor(8, 8.0 * INCH, 23.97 * INCH, |r| {
        let share = r / radius;
        (
            between(&chord, share) * INCH,
            (between(&angle, share) + degrees - 10.2).to_radians(),
            naca65(between(&lift, share), between(&thick, share)),
        )
    })
}

#[test]
fn a_ducted_fan_stands_with_the_thrust_the_readme_says() {
    let (turns, size) = (2400.0 / 60.0, 4.0 * FOOT);
    let duct = Duct {
        radius: 24.0 * INCH,
        ring: None,
        vanes: Some(Vanes {
            count: 9,
            chord: 6.3 * INCH,
            thickness: 0.09,
            behind: true,
        }),
        inlet: 0.03,
        outlet: 14.9 * FOOT * FOOT,
    };
    // The angle, CT and CP standing (figure 4), and the deviations' ranges.
    for (degrees, thrust, power, thrusts, powers) in [
        (11.0, 0.35, 0.135, -0.35..-0.2, -0.38..-0.22),
        (15.0, 0.42, 0.185, -0.25..-0.1, -0.3..-0.15),
        (23.0, 0.615, 0.32, -0.12..0.02, -0.17..-0.03),
        (27.0, 0.73, 0.43, -0.1..0.05, -0.17..-0.02),
        (35.0, 0.94, 0.67, -0.1..0.07, -0.2..-0.05),
    ] {
        let made = mort(degrees);
        let found = DuctedRotor::new(&made, duct)
            .expect("a fan")
            .standing(rpm(2400.0), &air(), &Control::none())
            .expect("a thrust");
        let scale = air().density * turns * turns * size.powi(4);
        let (ct, cp) = (found.thrust / scale, found.power / (scale * turns * size));
        println!(
            "{degrees}°: CT {ct:.3} measured {thrust}, CP {cp:.3} measured {power}, figure of merit {:.2}",
            found.figure_of_merit
        );
        assert!(thrusts.contains(&(ct / thrust - 1.0)));
        assert!(powers.contains(&(cp / power - 1.0)));
        assert!((0.65..0.84).contains(&found.figure_of_merit));
    }
}

/// Martin and Tung, "Performance and Flowfield Measurements on a 10-inch
/// Ducted Rotor VTOL UAV" (2004). The report does not give the two blades'
/// chord, pitch and section: they are set here so that the open rotor has its
/// measured thrust, and what the duct changes is held against the report.
#[test]
fn a_duct_and_its_tip_gap_change_a_rotor_as_measured() {
    let (radius, rotation) = (5.0 * INCH, rpm(9000.0));
    let made = |gap: f64, pitch: f64| {
        rotor(2, 0.33 * radius, radius * (1.0 - gap), |r| {
            (
                0.2 * radius,
                (pitch / (2.0 * PI * r)).atan(),
                Outline::naca4(0.06, 0.4, 0.12),
            )
        })
    };
    let scale = air().density * PI * radius * radius * (rotation * radius).powi(2);
    let merit =
        |ct: f64, power: f64| ct.powf(1.5) / 2f64.sqrt() * scale * rotation * radius / power;
    let operation = Operation {
        speed: 0.0,
        rotation,
        air: air(),
    };
    let open = |pitch: f64| {
        let found = made(0.01, pitch)
            .performance(&operation, &Control::none())
            .expect("an open rotor");
        (found.thrust / scale, found.power)
    };
    let (mut low, mut high) = (0.2 * radius, 1.5 * radius);
    for _ in 0..20 {
        let middle = 0.5 * (low + high);
        if open(middle).0 < 0.0188 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let (open_thrust, open_power) = open(low);
    assert!((open_thrust - 0.0188).abs() < 3e-4);
    let mut last = f64::INFINITY;
    for (gap, thrust, figure) in [(0.01, 1.37, 1.52), (0.02, 1.33, 1.17), (0.04, 1.20, 1.05)] {
        let blades = made(gap, low);
        let hub = blades.hub_radius();
        let duct = Duct {
            inlet: 0.03,
            outlet: PI * radius * radius * 0.96,
            ..open_duct(radius, hub)
        };
        let found = DuctedRotor::new(&blades, duct)
            .expect("a fan")
            .standing(rotation, &air(), &Control::none())
            .expect("a thrust");
        let ct = found.thrust / scale;
        let ratio = ct / open_thrust;
        let merits = merit(ct, found.power) / merit(open_thrust, open_power);
        println!(
            "gap {gap}: thrust {ratio:.3} times the open rotor's, measured {thrust}; figure of merit {merits:.2} times, measured {figure}"
        );
        assert!((-0.3..0.05).contains(&(ratio / thrust - 1.0)));
        assert!((merits / figure - 1.0).abs() < 0.3);
        assert!(ratio < last, "a wider gap costs thrust");
        last = ratio;
    }
}

#[test]
fn a_tip_ring_takes_power_and_a_wider_gap_takes_pressure() {
    let made = bell(25.0);
    let hub = 7.24 * INCH;
    let flow = 0.38 * 60.0 * (21.0 * INCH).powi(3);
    let at = |duct: Duct| {
        DuctedRotor::new(&made, duct)
            .expect("a fan")
            .at_flow(flow, rpm(3600.0), &air(), &Control::none())
            .expect("a flow")
    };
    let tight = at(open_duct(10.52 * INCH, hub));
    let wide = at(open_duct(10.70 * INCH, hub));
    assert!(wide.efficiency < tight.efficiency);
    let ring = |gap: f64| {
        let outer = 10.6 * INCH;
        at(Duct {
            ring: Some(TipRing {
                outer,
                width: 1.0 * INCH,
            }),
            ..open_duct(outer + gap * INCH, hub)
        })
    };
    assert!(ring(0.2).efficiency < ring(0.02).efficiency);
    let vanes = at(Duct {
        vanes: Some(Vanes {
            count: 25,
            chord: 2.0 * INCH,
            thickness: 0.1,
            behind: true,
        }),
        ..open_duct(10.52 * INCH, hub)
    });
    assert!(vanes.pressure > tight.pressure && vanes.torque == tight.torque);
}

#[test]
fn a_curve_ends_where_the_pressure_does() {
    let made = bell(25.0);
    let fan = DuctedRotor::new(&made, open_duct(10.53 * INCH, 7.24 * INCH)).expect("a fan");
    let curve = fan
        .curve(rpm(3600.0), &air(), &Control::none())
        .expect("a curve");
    assert!(curve.points.windows(2).all(|w| w[0].flow < w[1].flow));
    let (first, last) = (curve.points[0], curve.points[curve.points.len() - 1]);
    assert!(last.pressure.abs() < 1e-3 * first.pressure);
    assert!(curve.points.iter().all(|p| p.total_pressure > p.pressure));
    assert!(curve.best.efficiency > 0.4 && curve.best.efficiency < 0.9);
}

#[test]
fn what_is_no_duct_is_refused() {
    let made = bell(25.0);
    let hub = 7.24 * INCH;
    for radius in [10.4 * INCH, 12.0 * INCH] {
        assert!(matches!(
            DuctedRotor::new(&made, open_duct(radius, hub)),
            Err(PropellerError::Refused(_))
        ));
    }
    let fan = DuctedRotor::new(&made, open_duct(10.53 * INCH, hub)).expect("a fan");
    assert!(fan.curve(0.0, &air(), &Control::none()).is_err());
    assert!(fan.curve(rpm(20_000.0), &air(), &Control::none()).is_err());
}
