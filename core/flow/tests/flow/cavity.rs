// SPDX-License-Identifier: MIT
//! A square box of air whose lid slides: the speeds on its middle line
//! against Ghia, Ghia and Shin, "High-Re solutions for incompressible flow
//! using the Navier-Stokes equations and a multigrid method", J. Comput.
//! Phys. 48 (1982) 387-411, table I (129 cells a side).

use mitcad_flow::Backend;
use mitcad_flow::cpu::Cpu;
use mitcad_flow::tank::{Side, Start, Tank};

use crate::common::{empty, moving, single};

/// The height, and the speed along the lid's over the lid's there at
/// Reynolds numbers 100, 400 and 1000.
const GHIA: [[f64; 4]; 15] = [
    [0.9766, 0.84123, 0.75837, 0.65928],
    [0.9688, 0.78871, 0.68439, 0.57492],
    [0.9609, 0.73722, 0.61756, 0.51117],
    [0.9531, 0.68717, 0.55892, 0.46604],
    [0.8516, 0.23151, 0.29093, 0.33304],
    [0.7344, 0.00332, 0.16256, 0.18719],
    [0.6172, -0.13641, 0.02135, 0.05702],
    [0.5000, -0.20581, -0.11477, -0.06080],
    [0.4531, -0.21090, -0.17119, -0.10648],
    [0.2813, -0.15662, -0.32726, -0.27805],
    [0.1719, -0.10150, -0.24299, -0.38289],
    [0.1016, -0.06434, -0.14612, -0.29730],
    [0.0703, -0.04775, -0.10338, -0.22220],
    [0.0625, -0.04192, -0.09266, -0.20196],
    [0.0547, -0.03717, -0.08186, -0.18109],
];

/// The largest difference from the table on the middle line, in the lid's
/// speeds, with `n` cells a side after the lid has slid `slides` sides.
pub fn difference(n: usize, column: usize, slides: f64) -> f64 {
    let reynolds = [100.0, 400.0, 1000.0][column];
    let lid = 0.08;
    let sides = [
        [Side::still(), Side::still()],
        [Side::still(), moving([lid, 0.0, 0.0])],
        [Side::Periodic, Side::Periodic],
    ];
    let tank = Tank::new(&single(
        [n, n, 1],
        sides,
        lid * n as f64 / reynolds,
        &empty,
        Start::Uniform([0.0; 3]),
    ))
    .expect("a tank");
    let mut cpu = Cpu::new(&tank, 1);
    cpu.run((slides * n as f64 / lid) as usize, false, &mut Vec::new())
        .expect("steps");
    let flow = cpu.now(0).expect("a flow");
    // The middle line runs between two columns of cells.
    let at = |j: usize| -> f64 {
        let row = n * j;
        0.5 * f64::from(flow[row + n / 2 - 1][1] + flow[row + n / 2][1]) / lid
    };
    GHIA.iter()
        .map(|row| {
            let y = row[0] * n as f64 - 0.5;
            let j = (y.floor() as usize).min(n - 2);
            let t = y - j as f64;
            // By the parabola through the three nearest cells.
            let m = (y.round() as usize).clamp(1, n - 2);
            let s = y - m as f64;
            let (a, b, c) = (at(m - 1), at(m), at(m + 1));
            let near_lid = j + 2 >= n;
            let value = if near_lid {
                at(j) + t * (at(j + 1) - at(j))
            } else {
                b + 0.5 * s * (c - a) + 0.5 * s * s * (a - 2.0 * b + c)
            };
            (value - row[column + 1]).abs()
        })
        .fold(0.0, f64::max)
}

#[test]
fn the_air_under_a_sliding_lid_turns_as_published() {
    let off = difference(48, 0, 20.0);
    println!("Re 100, 48 cells: {:.2} % of the lid's speed", 100.0 * off);
    assert!(off < 0.02, "{off}");
}
