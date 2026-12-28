// SPDX-License-Identifier: MIT
//! The cooling's published and measured cases at the sizes a study uses
//! (mitcad#6431): minutes to hours, so they run only with
//! `MITCAD_FLOW_BENCHMARKS` set (`benchmarks.rs`). `MITCAD_FLOW_CELL` gives the
//! heat sinks another cell size (mm): what a solve needs grows with its third
//! power, and its time with the fourth.

use mitcad_flow::cooling::WarmAir;
use mitcad_flow::{
    BodyHeat, Control, CooledBody, CoolingProblem, CoolingResults, Detail, Opening, OpeningKind,
    Room, estimate_cooling, solve_cooling,
};

use crate::benchmarks::{asked, row};
use crate::common::{block, off};
use crate::cooling::{body, finned, problem, sink};
use crate::heat::{cavity, plate};

/// De Vahl Davis (1983) and House, Beckermann and Smith (1990), as `heat.rs`.
#[test]
fn the_warm_cavity_at_128_cells() {
    if !asked("warm-cavity") {
        return;
    }
    for (rayleigh, body, published) in [
        (1e3, None, 1.118),
        (1e4, None, 2.243),
        (1e5, None, 4.519),
        (1e6, None, 8.800),
        (1e5, Some(0.2), 4.626),
        (1e5, Some(1.0), 4.506),
        (1e5, Some(5.0), 4.322),
    ] {
        let found = cavity(128, rayleigh, body);
        row(
            &format!("cavity, Ra {rayleigh:.0e}, body {body:?}"),
            found,
            published,
        );
        assert!(off(found, published) < 0.02, "{found} for {published}");
    }
}

#[test]
fn the_plate_in_a_wind_at_400_cells() {
    if !asked("warm-plate") {
        return;
    }
    let off = plate([400, 120], 0.008, 150, 320);
    println!("| plate, Re 1500 to 3200 | {:.1} % |", 100.0 * off);
    assert!(off < 0.04, "{off}");
}

/// The upright heat sinks measured by Yazicioglu, "Performance of rectangular
/// fins on a vertical base in free convection heat transfer", thesis, Middle East
/// Technical University (2005), with the set-up as Tari and Mehrtash model it
/// (Int. J. Heat Mass Transfer 56 (2013) 574-593): aluminium, 180 mm wide, 250 mm
/// high, the base 5 mm, fins 3 mm thick and 25 mm deep, before a heated plate and
/// 100 mm of aerated concrete, in air of 20 °C. The mean temperatures (°C) by the
/// number of fins at 25, 50, 75, 100 and 125 W, read off a printed figure to
/// about 1 °C.
const MEASURED: [(usize, [f64; 5]); 5] = [
    (3, [54.0, 81.0, 103.0, 124.0, 144.0]),
    (6, [45.5, 65.5, 82.0, 99.0, 113.5]),
    (11, [45.5, 61.0, 75.5, 87.0, 98.5]),
    (16, [43.0, 58.0, 71.0, 82.0, 92.5]),
    (21, [45.0, 61.0, 75.0, 88.0, 99.5]),
];

fn measured(fins: usize, power: f64, cell: f64) -> CoolingProblem {
    let (surface, faces) = sink([180.0, 250.0, 5.0], (fins, 3.0, 25.0));
    let sink = CooledBody {
        surface,
        faces,
        conductivity: 130.0,
        emissivity: 0.2,
        heat: BodyHeat::None,
    };
    let heater = block([0.0, -5.0, 0.0], [180.0, 0.0, 250.0]);
    let concrete = block([-80.0, -105.0, -100.0], [260.0, -5.0, 350.0]);
    CoolingProblem {
        ambient: 20.0,
        detail: Detail::Cell(cell),
        ..problem(
            vec![
                sink,
                body(heater, 130.0, 0.2, BodyHeat::Power(power)),
                body(concrete, 0.15, 0.9, BodyHeat::None),
            ],
            cell,
        )
    }
}

/// The heat sinks' cells: `MITCAD_FLOW_CELL`, or `usual` (mm).
fn cell(usual: f64) -> f64 {
    std::env::var("MITCAD_FLOW_CELL").map_or(usual, |size| {
        size.trim().parse().expect("MITCAD_FLOW_CELL in mm")
    })
}

/// A solve, with what it takes said before it and how it ended after.
fn solved(what: &str, problem: &CoolingProblem) -> CoolingResults {
    let room = Room::new(problem, 1.0).expect("a room");
    let needs = estimate_cooling(&room, true);
    println!(
        "{what}: {:.1} million cells, {:.1} GB",
        needs.cells as f64 * 1e-6,
        needs.memory as f64 * 1e-9
    );
    let results = match solve_cooling(problem, &Control::none()) {
        Ok(results) => results,
        Err(error) => panic!("{what}: {error}"),
    };
    println!(
        "{what} on {}: {:.0} s, {} after {:.0} lengths, balance {:+.2} %, change {:?}, Ra {:.1e}",
        results.flow.device,
        results.flow.seconds,
        results.flow.ended.as_str(),
        results.flow.travel,
        100.0 * results.balance,
        results.change,
        results.rayleigh
    );
    assert!(results.balance.abs() < 0.01);
    results
}

fn mean(fins: usize, power: f64, cell: f64) -> f64 {
    let what = format!("{fins} fins, {power} W, cells of {cell} mm");
    solved(&what, &measured(fins, power, cell)).bodies[0].mean
}

/// Each heat sink at 25, 75 and 125 W: how far its warmth is from the measured.
/// One alone by `heat-sinks-<fins>`, one of its powers by
/// `heat-sinks-<fins>-<watts>`. Cells of 3 mm are what Fine gives this set-up;
/// they are as thick as the fins.
#[test]
fn the_measured_heat_sinks() {
    let all = asked("heat-sinks");
    for (fins, temperatures) in MEASURED {
        let sink = all || asked(&format!("heat-sinks-{fins}"));
        for (k, power) in [(0, 25.0), (2, 75.0), (4, 125.0)] {
            if sink || asked(&format!("heat-sinks-{fins}-{power}")) {
                row(
                    &format!("{fins} fins, {power} W, warmth"),
                    mean(fins, power, cell(3.0)) - 20.0,
                    temperatures[k] - 20.0,
                );
            }
        }
    }
}

/// Finer cells move the temperature by less each time.
#[test]
fn a_heat_sink_on_three_grids() {
    if !asked("heat-sink-grids") {
        return;
    }
    let found = [4.24, 3.0, 2.12].map(|cell| mean(11, 75.0, cell));
    println!("| 11 fins, 75 W, cells of 4.24, 3 and 2.12 mm | {found:.2?} | 75.5 |");
    assert!((found[2] - found[1]).abs() < (found[1] - found[0]).abs());
}

/// The heat sink of aluminium with 44 swaged fins that Teertstra's laboratory
/// measured in a duct: "Forced Convection Heat Transfer for Swaged Mixed Metal
/// Heatsinks", 2002 Inter Society Conference on Thermal Phenomena, 315-322
/// (<https://www.mhtlab.uwaterloo.ca/pdf_papers/mhtl02-6.pdf>). By the Reynolds
/// number of the air between the fins (over twice their gap): the resistance of
/// the base's mean and of its four places beside the heater (K/W, figures 7 and
/// 8) and the pressure lost (Pa, figure 9), read off to about 0.0005, 0.0005 and
/// 1.
const DUCTED: [(f64, [f64; 3]); 4] = [
    (742.0, [0.0785, 0.0998, 26.0]),
    (1144.0, [0.061, 0.0815, 38.0]),
    (1554.0, [0.0525, 0.073, 51.0]),
    (1962.0, [0.047, 0.0675, 66.0]),
];

/// Half of the duct, a wall in place of its middle, which passes no heat but
/// holds the air as the fins beside it do. The width along X, the fins along Y,
/// the air up Z as there. A fan blows into it whose curve crosses the measured
/// flow and pressure, falling to nothing at twice the flow.
#[test]
fn a_measured_heat_sink_in_a_duct_with_a_fan() {
    const LONG: f64 = 253.6;
    const BASE: f64 = 12.7;
    const DEEP: f64 = 49.0;
    const THICK: f64 = 1.2;
    const GAP: f64 = 2.23;
    const FINS: usize = 22;
    // Its base stands out this far past the last fin, and the duct's far wall a
    // gap off the fins' ends.
    const BESIDE: f64 = 2.5;
    // 133 V and 4.4 A, its half.
    const POWER: f64 = 292.0;
    let all = asked("ducted-heat-sink");
    let size = cell(0.75);
    let fins: Vec<[f64; 2]> = (0..FINS)
        .map(|k| {
            let left = GAP + k as f64 * (THICK + GAP);
            [left, left + THICK]
        })
        .collect();
    let wide = fins[FINS - 1][1] + BESIDE;
    let top = BASE + DEEP + GAP;
    let middle = 0.5 * GAP;
    let (surface, faces) = finned([wide, LONG, BASE], &fins, DEEP);
    // As much heat as 50 mm of glass wool lets through 3 mm of it do.
    let wall = |surface| body(surface, 0.002, 0.05, BodyHeat::None);
    let (from, to) = (-60.0, LONG + 40.0);
    let mut duct = block([-3.0, -11.0, from - 3.0], [wide + 3.0, top + 3.0, to + 3.0]);
    duct.extend(
        block([0.0, 0.0, from], [wide, top, to])
            .into_iter()
            .map(|[a, b, c]| [a, c, b]),
    );
    // Its air's ends, both on the outside of the wall.
    let ends = block([0.0, BASE, from - 3.0], [wide, top, to + 3.0]);
    // The heater under the base, off its middle as there.
    let hot = 132.75;
    let heater = block(
        [middle, -8.0, hot - 9.525],
        [middle + 50.5, 0.0, hot + 9.525],
    );
    let air = WarmAir::at(0.0, 25.0).expect("air");
    let open = (wide * (top - BASE) - FINS as f64 * THICK * DEEP) * 1e-6;
    for (reynolds, [whole, near, pressure]) in DUCTED {
        if !(all || asked(&format!("ducted-heat-sink-{reynolds}"))) {
            continue;
        }
        let flow = reynolds * air.viscosity() / (2.0 * GAP * 1e-3) * open;
        let case = CoolingProblem {
            openings: vec![
                Opening {
                    face: ends[0..2].to_vec(),
                    kind: OpeningKind::Fan {
                        curve: vec![[0.0, 2.0 * pressure], [2.0 * flow, 0.0]],
                        inward: true,
                    },
                },
                Opening {
                    face: ends[2..4].to_vec(),
                    kind: OpeningKind::Vent { open: 1.0 },
                },
            ],
            ..problem(
                vec![
                    CooledBody {
                        surface: surface.clone(),
                        faces: faces.clone(),
                        conductivity: 200.0,
                        emissivity: 0.05,
                        heat: BodyHeat::None,
                    },
                    body(heater.clone(), 200.0, 0.05, BodyHeat::Power(POWER)),
                    wall(duct.clone()),
                    // The duct's floor, level with the base's upper side.
                    wall(block([0.0, 0.0, from], [wide, BASE, 0.0])),
                    wall(block([0.0, 0.0, LONG], [wide, BASE, to])),
                ],
                size,
            )
        };
        let results = solved(&format!("ducted, Re {reynolds}, cells of {size} mm"), &case);
        // The ten thermocouples, of which the half has five: across from the
        // middle and along the air.
        let warm = |across: f64, along: f64| {
            let at = [middle + across, 1.0, along];
            results.temperature_at(at).expect("in the base") - case.ambient
        };
        let beside = [-15.875, 15.875].map(|off| warm(25.4, hot + off));
        let central = [-60.325, 60.325].map(|off| warm(0.0, hot + off));
        let corners = [19.65, LONG - 19.65].map(|along| warm(62.85, along));
        let sum = |of: [f64; 2]| of[0] + of[1];
        let mean = (2.0 * sum(beside) + sum(central) + 2.0 * sum(corners)) / 10.0;
        let made = 2.0 * POWER;
        let what = format!("ducted, Re {reynolds}");
        row(&format!("{what}, resistance (K/W)"), mean / made, whole);
        let source = 0.5 * sum(beside) / made;
        row(&format!("{what}, beside the heater (K/W)"), source, near);
        let fan = results.openings[0];
        row(
            &format!("{what}, flow (m³/h)"),
            3600.0 * fan.flow,
            3600.0 * flow,
        );
        row(&format!("{what}, pressure (Pa)"), fan.pressure, pressure);
        assert!(!results.checked(), "a fan's case is outside the range");
    }
}
