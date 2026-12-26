// SPDX-License-Identifier: MIT
//! The cooling's published and measured cases at the sizes a study uses
//! (mitcad#6431): minutes to hours, so they run only with
//! `MITCAD_FLOW_BENCHMARKS` set (`benchmarks.rs`).

use mitcad_flow::{BodyHeat, Control, CooledBody, CoolingProblem, Detail, solve_cooling};

use crate::benchmarks::{asked, row};
use crate::common::{block, off};
use crate::cooling::{body, problem, sink};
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

fn mean(fins: usize, power: f64, cell: f64) -> f64 {
    let results = solve_cooling(&measured(fins, power, cell), &Control::none()).expect("a cooling");
    println!(
        "{fins} fins, {power} W, {cell} mm on {}: {:.0} s, {} after {:.0} lengths, balance {:+.2} %, change {:?}, Ra {:.1e}",
        results.flow.device,
        results.flow.seconds,
        results.flow.ended.as_str(),
        results.flow.travel,
        100.0 * results.balance,
        results.change,
        results.rayleigh
    );
    assert!(results.balance.abs() < 0.01);
    results.bodies[0].mean
}

/// Each heat sink at 25, 75 and 125 W: how far its warmth is from the measured.
#[test]
fn the_measured_heat_sinks() {
    if !asked("heat-sinks") {
        return;
    }
    for (fins, temperatures) in MEASURED {
        for (k, power) in [(0, 25.0), (2, 75.0), (4, 125.0)] {
            row(
                &format!("{fins} fins, {power} W, warmth"),
                mean(fins, power, 1.5) - 20.0,
                temperatures[k] - 20.0,
            );
        }
    }
}

/// Finer cells move the temperature by less each time.
#[test]
fn a_heat_sink_on_three_grids() {
    if !asked("heat-sink-grids") {
        return;
    }
    let found = [3.0, 2.12, 1.5].map(|cell| mean(11, 75.0, cell));
    println!("| 11 fins, 75 W, cells of 3, 2.12 and 1.5 mm | {found:.2?} | 75.5 |");
    assert!((found[2] - found[1]).abs() < (found[1] - found[0]).abs());
}
