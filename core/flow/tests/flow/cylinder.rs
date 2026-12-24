// SPDX-License-Identifier: MIT
//! A round rod across a channel: Schaefer and Turek, "Benchmark computations
//! of laminar flow around a cylinder", Notes on Numerical Fluid Mechanics
//! 52 (1996) 547-566, cases 2D-1 (Reynolds number 20) and 2D-2 (100), with
//! the digits of the benchmark's reference solution.

use std::sync::Arc;

use mitcad_flow::Backend;
use mitcad_flow::cpu::Cpu;
use mitcad_flow::cuts::cuts;
use mitcad_flow::forces::{Reading, Track};
use mitcad_flow::problem::stirred;
use mitcad_flow::tank::{Side, Start, Tank};
use mitcad_flow::{Summary, Travel};

use crate::common::{off, rod, single};

/// Case 2D-1's drag coefficient. (Its lift, 0.010619, is a small
/// difference of large pressures: coarse cells do not give it.)
pub const DRAG_20: f64 = 5.579_535;

/// The rod with `n` cells across it (a multiple of 10: the channel is 4.1
/// of them high), its readings over `plan`, the travel in diameters at the
/// mean speed.
pub fn channel(n: usize, reynolds: f64, mean_speed: f64, plan: &Travel) -> Summary {
    let d = n as f64;
    let height = 4.1 * d;
    let profile = move |y: f64| {
        let t = (y / height).clamp(0.0, 1.0);
        [6.0 * mean_speed * t * (1.0 - t), 0.0, 0.0]
    };
    let body = rod(d, [2.0 * d, 2.0 * d], -10.0, 10.0);
    let bodies = |grid: &mitcad_voxel::VoxelGrid| cuts(grid, std::slice::from_ref(&body));
    let tank = Tank::new(&single(
        [22 * n, 41 * n / 10, 1],
        [
            [Side::Wall(Arc::new(move |p| profile(p[1]))), Side::Pressure],
            [Side::still(), Side::still()],
            [Side::Periodic, Side::Periodic],
        ],
        mean_speed * d / reynolds,
        &bodies,
        Start::By(Arc::new(move |p| (0.0, profile(p[1])))),
    ))
    .expect("a tank");
    let mut cpu = Cpu::new(&tank, 1);
    let mut samples = Vec::new();
    cpu.run((plan.most * d / mean_speed) as usize, false, &mut samples)
        .expect("steps");
    let over = 2.0 / (mean_speed * mean_speed * d);
    Track {
        readings: samples
            .iter()
            .enumerate()
            .map(|(k, s)| Reading {
                travel: (k + 1) as f64 * mean_speed / d,
                // Along the channel, along the rod, up.
                force: [s.force[0], s.force[2], s.force[1]].map(|f| f * over),
                torque: [0.0; 3],
            })
            .collect(),
    }
    .summary(plan)
}

#[test]
fn a_rod_in_a_channel_has_the_published_drag() {
    let plan = Travel {
        settle: 50.0,
        window: 5.0,
        most: 60.0,
        slow: 60.0,
    };
    let summary = channel(10, 20.0, 0.05, &plan);
    let drag = summary.force[0];
    println!(
        "Re 20, 10 cells: drag {drag:.4} ({:+.2} %), lift {:.4}",
        100.0 * (drag / DRAG_20 - 1.0),
        summary.force[2]
    );
    assert!(off(drag, DRAG_20) < 0.025, "{drag}");
    assert!(summary.settled);
}

/// A long round bar across the wind at a Reynolds number of 100, in the
/// product's tunnel (5 widths ahead and beside, 12 behind) with the product's
/// start and its own lengths. Published in open air: drag 1.33 to 1.34, lift
/// swinging by ±0.28 to ±0.37, Strouhal number 0.163 to 0.169 (table 2 of arXiv
/// 1901.08766); the walls 5 widths away raise the drag and the frequency.
/// Started evenly the wake holds still for these lengths: a drag of 1.29,
/// settled, and no vortices.
#[test]
fn a_bar_across_the_wind_sheds_from_the_products_start() {
    const N: usize = 10;
    let (d, speed) = (N as f64, 0.05);
    let middle = [5.5 * d, 5.5 * d];
    let body = rod(d, middle, -10.0, 10.0);
    let bodies = |grid: &mitcad_voxel::VoxelGrid| cuts(grid, std::slice::from_ref(&body));
    let half = 0.5 * d;
    let far = || Side::Far([speed, 0.0, 0.0]);
    let tank = Tank::new(&single(
        [18 * N, 11 * N, 1],
        [
            [far(), Side::Outlet],
            [far(), far()],
            [Side::Periodic, Side::Periodic],
        ],
        speed * d / 100.0,
        &bodies,
        stirred(
            speed,
            [middle[0] - half, middle[1] - half, -10.0],
            [middle[0] + half, middle[1] + half, 10.0],
            d,
        ),
    ))
    .expect("a tank");
    // The lengths at which a solve of a settled flow ends.
    let plan = Travel::default();
    let lengths = plan.settle + 2.0 * plan.window;
    let mut cpu = Cpu::new(&tank, 0);
    let mut samples = Vec::new();
    cpu.run((lengths * d / speed) as usize, false, &mut samples)
        .expect("steps");
    let over = 2.0 / (speed * speed * d);
    let summary = Track {
        readings: samples
            .iter()
            .enumerate()
            .map(|(k, s)| Reading {
                travel: (k + 1) as f64 * speed / d,
                // Along the wind, along the bar, up.
                force: [s.force[0], s.force[2], s.force[1]].map(|f| f * over),
                torque: [0.0; 3],
            })
            .collect(),
    }
    .summary(&plan);
    println!("Re 100, 10 cells: {summary:?}");
    assert!(summary.settled);
    assert!(
        (1.33..1.65).contains(&summary.force[0]),
        "{:?}",
        summary.force
    );
    let swing = summary.most[2] - summary.force[2];
    assert!((0.25..0.42).contains(&swing), "{swing}");
    let often = summary.shedding.expect("a frequency");
    assert!(off(often, 0.166) < 0.1, "{often}");
}
