// SPDX-License-Identifier: MIT
//! Rotors that the wind drives (mitcad#8139): what physics allows, the
//! correction for a strongly loaded rotor, both sides of the wind, the
//! curves, and three measured rotors with their sections' data estimated
//! from the outlines as a study does it.
//!
//! The measured values of all three are read from figures: about 1 % of the
//! figures' heights.

use std::f64::consts::PI;

use mitcad_airfoil::{Air, Outline, Polar, estimate};
use mitcad_propeller::station::Ring;
use mitcad_propeller::{
    Control, PropellerError, Rotor, Station, Turbine, WindOperation, WindPerformance, WindSide,
    wind_side,
};

use super::support::{air, plain, rotor, rpm, table};

/// The share of the wind's power that no rotor passes (Betz).
const BETZ: f64 = 16.0 / 27.0;

fn at(turbine: &Turbine, wind: f64, rotation: f64, air: Air) -> WindPerformance {
    let operation = WindOperation {
        wind,
        rotation,
        air,
    };
    turbine
        .performance(&operation, &Control::none())
        .expect("a performance")
}

/// Thirty blades almost without drag, shaped for a tip speed ratio, come
/// close to the most that can be taken from the wind; neither they nor
/// wider, narrower or turned ones pass it.
#[test]
fn no_rotor_takes_more_than_the_wind_has_to_give() {
    let rows: Vec<(f64, f64, f64)> = (-7..=7)
        .map(|i| {
            let degrees = 5.0 * f64::from(i);
            (degrees, 2.0 * PI * degrees.to_radians(), 1e-6)
        })
        .collect();
    let mut highest = 0.0f64;
    for design in [3.0, 6.0, 9.0] {
        for width in [0.7, 1.0, 1.4, 2.0] {
            for turned in [-3.0f64, 0.0, 3.0] {
                let inflow = |r: f64| 2.0 / 3.0 * (1.0 / (design * r)).atan();
                let made = rotor(
                    30,
                    0.05,
                    1.0,
                    |r| width * 8.0 * PI * r * (1.0 - inflow(r).cos()) / (30.0 * 0.6),
                    |r| inflow(r) - 0.6 / (2.0 * PI) + turned.to_radians(),
                    table(1e5, &rows, 50.0),
                )
                .without_hub_loss();
                let turbine = Turbine::new(&made, WindSide::Front);
                for share in [0.7, 1.0, 1.3] {
                    let found = at(&turbine, 10.0, 10.0 * share * design, air());
                    highest = highest.max(found.power_coefficient);
                }
            }
        }
    }
    println!("highest power coefficient {highest:.4} of {BETZ:.4}");
    assert!(highest < BETZ && highest > 0.95 * BETZ, "{highest}");
}

/// A ring that is loaded more and more, blade by hair's breadth wider: the
/// air's speed at it goes on without a step where the correction takes over
/// from the momentum balance, and without a kink.
#[test]
fn the_correction_begins_without_a_step() {
    let polar = estimate::estimate(&Outline::naca4(0.04, 0.4, 0.12), 8.0).expect("data");
    // A turbine's section, its bent side down the wind.
    let section = |attack: f64| {
        let read = polar.at(-attack, 5e5);
        mitcad_airfoil::Reading {
            cl: -read.cl,
            cm: -read.cm,
            attached_lift: -read.attached_lift,
            ..read
        }
    };
    for share in [0.6, 0.97] {
        let taken: Vec<(f64, bool)> = (0..400)
            .map(|i| {
                let ring = Ring {
                    speed: 10.0,
                    rotation: 70.0,
                    radius: share,
                    hub_radius: 0.1,
                    tip_radius: 1.0,
                    blades: 3,
                    chord: 0.03 + 5e-4 * f64::from(i),
                    twist: 2.0f64.to_radians(),
                    hub_loss: true,
                };
                let flow = ring.solve_in_wind(&section).expect("a flow");
                (1.0 - flow.speed * flow.inflow.sin() / 10.0, flow.outside)
            })
            .collect();
        let begins = taken
            .iter()
            .position(|(_, corrected)| *corrected)
            .expect("the correction begins");
        assert!(begins > 3 && begins < 397, "{share}: at {begins}");
        let step = |i: usize| taken[i + 1].0 - taken[i].0;
        for i in begins - 3..begins + 2 {
            let (before, after) = (step(i), step(i + 1));
            assert!(before > 0.0 && after > 0.0, "{share}: {before} {after}");
            assert!(
                (after / before - 1.0).abs() < 0.1,
                "{share}: {before} {after}"
            );
        }
    }
}

/// The same rotor in a mirror is the same in the wind from the other side,
/// and the wind is found on the side a blade is made for.
#[test]
fn the_wind_comes_from_either_side() {
    let build = |twist: f64, camber: f64| {
        let outline = Outline::naca4(camber, 0.4, 0.14);
        let data = estimate::estimate(&outline, 9.0).expect("data");
        rotor(
            3,
            0.1,
            1.0,
            |r| 0.13 - 0.07 * r,
            |r| twist * ((1.0 / (6.0 * r)).atan() * 0.66 - 0.06),
            data,
        )
    };
    // A turbine's blade: seen as a propeller it leads into the wind and is
    // bent away from it.
    let (front, behind) = (build(1.0, -0.04), build(-1.0, 0.04));
    for (made, side) in [(&front, WindSide::Front), (&behind, WindSide::Behind)] {
        assert_eq!(wind_side(made, &Control::none()).expect("a side"), side);
    }
    for turning in [0.0, 20.0, 50.0] {
        let a = at(&Turbine::new(&front, WindSide::Front), 8.0, turning, air());
        let b = at(
            &Turbine::new(&behind, WindSide::Behind),
            8.0,
            turning,
            air(),
        );
        assert!((a.torque / b.torque - 1.0).abs() < 1e-6, "{a:?} {b:?}");
        assert!((a.thrust / b.thrust - 1.0).abs() < 1e-6);
        assert!(a.torque > 0.0 && a.thrust > 0.0, "{turning}: {a:?}");
    }
    // A propeller without its motor: the wind it would fly into.
    assert_eq!(
        wind_side(&plain(), &Control::none()).expect("a side"),
        WindSide::Front
    );
}

#[test]
fn the_curves_have_their_best_speed_on_top_and_what_is_no_wind_is_refused() {
    let turbine = Turbine::new(&phase_vi(), WindSide::Behind);
    let operation = WindOperation {
        wind: 7.0,
        rotation: rpm(72.0),
        air: air(),
    };
    let none = Control::none();
    let curves = turbine.curves(&operation, &none).expect("curves");
    let best = curves.best.expect("a best speed");
    assert!(curves.by_ratio.iter().all(|p| p.power <= best.power));
    assert!(curves.by_ratio.contains(&best), "{best:?}");
    assert!(best.tip_speed_ratio > 4.0 && best.tip_speed_ratio < 8.0);
    // It starts by itself, and turns idle faster than at its best.
    let still = curves.by_ratio[0];
    assert!(still.rotation == 0.0 && still.power == 0.0 && still.torque > 0.0);
    assert!(curves.runaway.expect("an end") > best.rotation);
    // At its best speed a rotor gives in no wind less than at a given one.
    for given in &curves.by_wind {
        let most = curves
            .by_wind_at_best
            .iter()
            .find(|p| p.wind == given.wind)
            .map_or(0.0, |p| p.power);
        assert!(given.power <= most * 1.001, "{given:?} {most}");
    }

    let why = |wind: f64, rotation: f64| match turbine.performance(
        &WindOperation {
            wind,
            rotation,
            air: air(),
        },
        &none,
    ) {
        Err(PropellerError::Refused(why)) => why,
        other => panic!("not refused: {other:?}"),
    };
    assert!(why(0.0, 7.0).contains("no wind"));
    assert!(why(7.0, 60.0).contains("times the speed of sound"));
}

/// How far a calculated value is from a measured one, %.
fn off(found: f64, measured: f64) -> f64 {
    100.0 * (found / measured - 1.0)
}

/// A rotor from (radius m, chord m, twist toward the wind in degrees), whose
/// bent sides lie where a propeller's would: the wind comes from behind.
fn built(
    blades: usize,
    radius: f64,
    rows: &[(f64, f64, f64)],
    section: impl Fn(usize) -> usize,
    outlines: &[Outline],
) -> Rotor {
    let hub = rows[0].0;
    let chord = rows.iter().map(|row| row.1).sum::<f64>() / rows.len() as f64;
    let data: Vec<Polar> = outlines
        .iter()
        .map(|o| estimate::estimate(o, (radius - hub) / chord).expect("data"))
        .collect();
    let stations = rows
        .iter()
        .enumerate()
        .map(|(i, &(radius, chord, twist))| Station {
            radius,
            chord,
            twist: -twist.to_radians(),
            section: section(i),
        })
        .collect();
    Rotor::new(blades, hub, radius, stations, data).expect("a rotor")
}

fn outline(points: &[[f64; 2]]) -> Outline {
    Outline::on_chord(points, [0.0, 0.0], [1.0, 0.0]).expect("an outline")
}

// ---------------------------------------------------------------------------
// The NREL's Phase VI rotor, two blades, 10 m, in the 24.4 x 36.6 m wind tunnel
//
// Hand, Simms, Fingersh, Jager, Cotrell, Schreck and Larwood, "Unsteady
// Aerodynamics Experiment Phase VI: Wind Tunnel Test Configurations and
// Available Data Campaigns", NREL/TP-500-29955 (2001), tables A-1 and A-2.

/// The upper and the lower side of the S809: x, y, x, y by the chord.
const S809: &[[f64; 4]] = &[
    [0.00037, 0.00275, 0.00140, -0.00498],
    [0.00575, 0.01166, 0.00933, -0.01272],
    [0.01626, 0.02133, 0.02321, -0.02162],
    [0.03158, 0.03136, 0.04223, -0.03144],
    [0.05147, 0.04143, 0.06579, -0.04199],
    [0.07568, 0.05132, 0.09325, -0.05301],
    [0.10390, 0.06082, 0.12397, -0.06408],
    [0.13580, 0.06972, 0.15752, -0.07467],
    [0.17103, 0.07786, 0.19362, -0.08447],
    [0.20920, 0.08505, 0.23175, -0.09326],
    [0.24987, 0.09113, 0.27129, -0.10060],
    [0.29259, 0.09594, 0.31188, -0.10589],
    [0.33689, 0.09933, 0.35328, -0.10866],
    [0.38223, 0.10109, 0.39541, -0.10842],
    [0.42809, 0.10101, 0.43832, -0.10484],
    [0.47384, 0.09843, 0.48234, -0.09756],
    [0.52005, 0.09237, 0.52837, -0.08697],
    [0.56801, 0.08356, 0.57663, -0.07442],
    [0.61747, 0.07379, 0.62649, -0.06112],
    [0.66718, 0.06403, 0.67710, -0.04792],
    [0.71606, 0.05462, 0.72752, -0.03558],
    [0.76314, 0.04578, 0.77668, -0.02466],
    [0.80756, 0.03761, 0.82348, -0.01559],
    [0.84854, 0.03017, 0.86677, -0.00859],
    [0.88537, 0.02335, 0.90545, -0.00370],
    [0.91763, 0.01694, 0.93852, -0.00075],
    [0.94523, 0.01101, 0.96509, 0.00054],
    [0.96799, 0.00600, 0.98446, 0.00065],
    [0.98528, 0.00245, 0.99612, 0.00024],
];

/// Radius and chord in m, twist in degrees with the zero at 3.772 m.
const PHASE_VI: &[(f64, f64, f64)] = &[
    (1.2575, 0.737, 20.040),
    (1.343, 0.728, 18.074),
    (1.510, 0.711, 14.292),
    (1.648, 0.697, 11.909),
    (1.952, 0.666, 7.979),
    (2.257, 0.636, 5.308),
    (2.562, 0.605, 3.425),
    (2.867, 0.574, 2.083),
    (3.172, 0.543, 1.150),
    (3.476, 0.512, 0.494),
    (3.781, 0.482, -0.015),
    (4.086, 0.451, -0.475),
    (4.391, 0.420, -0.920),
    (4.696, 0.389, -1.352),
    (5.000, 0.358, -1.775),
    (5.029, 0.355, -1.815),
];

/// Sequence S: upwind, no yaw, 72 revolutions per minute, the tip pitched by
/// 3°. Wind in m/s, thrust in N (from the pressures at five radii), torque in
/// N·m (from the shaft's strain gauges), read from figure 9 of Potsdam and
/// Mavriplis, "Unstructured Mesh CFD Aerodynamic Analysis of the NREL Phase
/// VI Rotor", AIAA 2009-1221.
const SEQUENCE_S: &[(f64, f64, f64)] = &[
    (7.0, 1165.0, 796.0),
    (10.0, 1660.0, 1343.0),
    (13.0, 2012.0, 1308.0),
    (15.0, 2265.0, 1167.0),
    (20.0, 2992.0, 1110.0),
    (25.0, 3883.0, 1487.0),
];

fn phase_vi() -> Rotor {
    let mut points = vec![[1.0, 0.0]];
    points.extend(S809.iter().rev().map(|p| [p[0], p[1]]));
    points.push([0.0, 0.0]);
    points.extend(S809.iter().map(|p| [p[2], p[3]]));
    // The tip's own twist is −1.815°, so 3° at the tip are 4.815° here.
    let rows: Vec<_> = PHASE_VI
        .iter()
        .map(|&(r, c, twist)| (r, c, twist + 4.815))
        .collect();
    built(2, 5.029, &rows, |_| 0, &[outline(&points)])
}

/// What README and the study's limits promise: while the blades' flow holds,
/// a tenth; past the stall the power comes out far too high.
#[test]
fn a_rotor_of_ten_meters_is_met_until_it_stalls() {
    let turbine = Turbine::new(&phase_vi(), WindSide::Behind);
    for &(wind, thrust, torque) in SEQUENCE_S {
        let found = at(&turbine, wind, rpm(72.0), air());
        let (thrust, torque) = (off(found.thrust, thrust), off(found.torque, torque));
        println!(
            "{wind} m/s: thrust {thrust:+.1} %, power {torque:+.1} %, stalled {:.0} %",
            100.0 * found.stalled
        );
        let (thrusts, powers) = if wind < 10.0 {
            (-5.0..5.0, -12.0..0.0)
        } else {
            (-28.0..15.0, -15.0..70.0)
        };
        assert!(thrusts.contains(&thrust), "{wind} m/s: thrust {thrust}");
        assert!(powers.contains(&torque), "{wind} m/s: power {torque}");
    }
}

// ---------------------------------------------------------------------------
// A turbine of 0.8 m, three blades, in a cavitation tunnel
//
// Bahaj, Batten and McCann, "Experimental verifications of numerical
// predictions for the hydrodynamic performance of horizontal axis marine
// current turbines", Renewable Energy 32 (2007) 2479-2490. Its blade, the
// water's speed of 1.7 m/s, the pitch of 5° and the measured coefficients are
// taken from the report "Generalised tide-to-wire model" (RealTide, D3.1),
// tables 9 to 11 and figure 27. Water at 15 °C; the Reynolds numbers are those
// of a small wind turbine.

/// The half thickness of the NACA 63-018 by the chord, from which the thinner
/// and thicker ones are scaled (Abbott and von Doenhoff, "Theory of Wing
/// Sections").
const HALF_018: &[[f64; 2]] = &[
    [0.00107, 0.00539],
    [0.00428, 0.01164],
    [0.00961, 0.01861],
    [0.01704, 0.02561],
    [0.02653, 0.03214],
    [0.05156, 0.04442],
    [0.08427, 0.05620],
    [0.12408, 0.06688],
    [0.17033, 0.07607],
    [0.22221, 0.08336],
    [0.27886, 0.08820],
    [0.33928, 0.09007],
    [0.40245, 0.08839],
    [0.46730, 0.08321],
    [0.53270, 0.07515],
    [0.59755, 0.06502],
    [0.66072, 0.05373],
    [0.72114, 0.04216],
    [0.77779, 0.03117],
    [0.82967, 0.02149],
    [0.87592, 0.01359],
    [0.91573, 0.00761],
    [0.94844, 0.00368],
    [0.97347, 0.00157],
    [0.99039, 0.00053],
];

const SMALL: &[(f64, f64, f64)] = &[
    (0.08, 0.05000, 15.0),
    (0.10, 0.04812, 12.1),
    (0.12, 0.04624, 9.5),
    (0.14, 0.04436, 7.6),
    (0.16, 0.04252, 6.1),
    (0.18, 0.04064, 4.9),
    (0.20, 0.03876, 3.9),
    (0.22, 0.03688, 3.1),
    (0.24, 0.03500, 2.4),
    (0.26, 0.03312, 1.9),
    (0.28, 0.03124, 1.5),
    (0.30, 0.02936, 1.2),
    (0.32, 0.02752, 0.9),
    (0.34, 0.02564, 0.6),
    (0.36, 0.02376, 0.4),
    (0.38, 0.02188, 0.2),
    (0.40, 0.02000, 0.0),
];

/// Tip speed ratio, thrust and power coefficient.
const SMALL_MEASURED: &[(f64, f64, f64)] = &[
    (4.5, 0.680, 0.434),
    (5.5, 0.770, 0.461),
    (6.5, 0.835, 0.453),
    (7.5, 0.892, 0.416),
    (8.5, 0.914, 0.371),
];

/// A NACA 63-8xx: the mean line a = 1 for a lift of 0.8.
fn naca_63_8(thickness: f64) -> Outline {
    let side = |sign: f64| {
        HALF_018.iter().map(move |&[x, half]| {
            let line = -0.8 / (4.0 * PI) * ((1.0 - x) * (1.0 - x).ln() + x * x.ln());
            [x, line + sign * half * thickness / 0.18]
        })
    };
    let mut points = vec![[1.0, 0.0]];
    points.extend(side(1.0).rev());
    points.push([0.0, 0.0]);
    points.extend(side(-1.0));
    outline(&points)
}

#[test]
fn a_small_turbine_is_met() {
    let rows: Vec<_> = SMALL
        .iter()
        .map(|&(r, c, twist)| (r, c, twist + 5.0))
        .collect();
    // The report's five parts of the blade.
    let part = |i: usize| match i {
        0 => 0,
        1 => 1,
        2..=4 => 2,
        5..=10 => 3,
        _ => 4,
    };
    let outlines = [0.24, 0.21, 0.18, 0.15, 0.12].map(naca_63_8);
    let turbine = Turbine::new(&built(3, 0.4, &rows, part, &outlines), WindSide::Behind);
    let water = mitcad_airfoil::air::water(15.0).expect("water");
    for &(ratio, thrust, power) in SMALL_MEASURED {
        let found = at(&turbine, 1.7, ratio * 1.7 / 0.4, water);
        let thrust = off(found.thrust_coefficient, thrust);
        let power = off(found.power_coefficient, power);
        println!("tip speed ratio {ratio}: thrust {thrust:+.1} %, power {power:+.1} %");
        assert!((-13.0..2.0).contains(&thrust), "{ratio}: thrust {thrust}");
        assert!((-21.0..-5.0).contains(&power), "{ratio}: power {power}");
    }
}

// ---------------------------------------------------------------------------
// A propeller that the wind drives, 1.219 m, two blades
//
// Hartman, "Negative Thrust and Torque Characteristics of an
// Adjustable-Pitch Metal Propeller", NACA Report 464 (1933), figures 2 and 3:
// a 4/9 model of the Navy's No. 4412 of 9 ft, whose blade Weick's "Working
// Charts for the Selection of Aluminum Alloy Propellers of a Standard Form",
// NACA Report 350 (1930), figure 1, has in inches. A nacelle stood behind it.

/// Radius, chord, blade angle with 20.4° at 75 % of the radius, thickness.
const BLADE_4412: &[(f64, f64, f64, f64)] = &[
    (12.0, 6.54, 37.6, 1.63),
    (18.0, 7.12, 32.3, 1.08),
    (24.0, 7.25, 27.8, 0.86),
    (30.0, 7.07, 24.4, 0.69),
    (36.0, 6.45, 21.8, 0.56),
    (42.0, 5.42, 19.9, 0.40),
    (48.0, 4.05, 18.3, 0.26),
    (51.0, 3.31, 17.6, 0.18),
];

/// The upper side over the flat lower one by the greatest thickness, from
/// 2.5 % of the chord on: the report's section at 24 in.
const UPPER_4412: &[[f64; 2]] = &[
    [0.025, 0.407],
    [0.05, 0.593],
    [0.1, 0.791],
    [0.2, 0.953],
    [0.3, 1.0],
    [0.4, 0.988],
    [0.5, 0.953],
    [0.6, 0.872],
    [0.7, 0.744],
    [0.8, 0.558],
    [0.9, 0.349],
];

/// Blade angle at 75 % of the radius, `nD/V`, thrust by `ρ V² D²`, torque by
/// `ρ V² D³`: down the wind, and with the rotation.
const WINDMILL: &[(f64, f64, f64, f64)] = &[
    (22.0, 0.8, 0.0146, 0.00097),
    (22.0, 0.6, 0.0267, 0.00303),
    (22.0, 0.4, 0.0274, 0.00346),
    (17.0, 0.8, 0.0346, 0.00267),
    (17.0, 0.6, 0.0353, 0.00314),
    (17.0, 0.4, 0.0314, 0.00326),
    (12.0, 0.8, 0.0492, 0.00294),
    (12.0, 0.6, 0.0443, 0.00307),
    (12.0, 0.4, 0.0374, 0.00301),
    (7.0, 0.8, 0.0623, 0.00226),
    (7.0, 0.6, 0.0532, 0.00235),
    (7.0, 0.4, 0.0430, 0.00228),
];

#[test]
fn a_propeller_driven_by_the_wind_is_met_roughly() {
    let inch = 0.0254 * 4.0 / 9.0;
    let (radius, wind) = (54.0 * inch, 30.0);
    let diameter = 2.0 * radius;
    let outlines: Vec<Outline> = BLADE_4412
        .iter()
        .map(|&(_, chord, _, thickness)| {
            let mut points = vec![[1.0, 0.07 * thickness / chord]];
            points.extend(
                UPPER_4412
                    .iter()
                    .rev()
                    .map(|&[x, y]| [x, y * thickness / chord]),
            );
            points.push([0.0, 0.1 * thickness / chord]);
            points.extend([[0.003, 0.0], [0.5, 0.0], [1.0, 0.0]]);
            outline(&points)
        })
        .collect();
    for &(angle, turns, thrust, torque) in WINDMILL {
        let rows: Vec<_> = BLADE_4412
            .iter()
            // The bent side faces the wind, as a propeller's does: `built`
            // turns the angle round, so it goes in with the other sign.
            .map(|&(r, chord, own, _)| (r * inch, chord * inch, -(own - 20.375 + angle)))
            .collect();
        let turbine = Turbine::new(&built(2, radius, &rows, |i| i, &outlines), WindSide::Front);
        let found = at(&turbine, wind, 2.0 * PI * turns * wind / diameter, air());
        let size = air().density * (wind * diameter).powi(2);
        let thrust = off(found.thrust / size, thrust);
        let torque = off(found.torque / (size * diameter), torque);
        println!("{angle}° at nD/V {turns}: thrust {thrust:+.1} %, torque {torque:+.1} %");
        assert!(
            (-42.0..-10.0).contains(&thrust),
            "{angle}° {turns}: {thrust}"
        );
        assert!(
            (-40.0..55.0).contains(&torque),
            "{angle}° {turns}: {torque}"
        );
    }
}
