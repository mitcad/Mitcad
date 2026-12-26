// SPDX-License-Identifier: MIT
//! Flows with an exact solution, and what the method keeps exactly.

use std::sync::Arc;

use mitcad_flow::cpu::Cpu;
use mitcad_flow::cuts::cuts;
use mitcad_flow::tank::{Layout, Side, Start, Tank};
use mitcad_flow::{Backend, Macro, Sample};

use crate::common::{block, empty, moving, off, periodic, single, sphere};

fn run(cpu: &mut Cpu<'_>, steps: usize) -> Vec<Sample> {
    let mut samples = Vec::new();
    cpu.run(steps, false, &mut samples).expect("steps");
    samples
}

/// The momentum of a box's flow.
fn momentum(flow: &[Macro]) -> [f64; 3] {
    [1, 2, 3].map(|d| {
        flow.iter()
            .map(|m| f64::from(m[d]) * (1.0 + f64::from(m[0])))
            .sum()
    })
}

/// A shear wave carried along decays at the viscosity asked for.
#[test]
fn a_shear_wave_decays_at_the_viscosity() {
    const N: usize = 32;
    let (nu, u0, carried) = (0.01, 0.01, 0.05);
    let k = std::f64::consts::TAU / N as f64;
    let start = Start::By(Arc::new(move |p| {
        (0.0, [carried, u0 * (k * p[0]).sin(), 0.0])
    }));
    let tank = Tank::new(&single([N, 4, 4], periodic(), nu, &empty, start)).expect("a tank");
    let mut cpu = Cpu::new(&tank, 1);
    // The wave's strength, wherever it was carried.
    let strength = |cpu: &mut Cpu<'_>| {
        let flow = cpu.now(0).expect("a flow");
        let part = |f: fn(f64) -> f64| -> f64 {
            (0..N)
                .map(|i| f64::from(flow[i][2]) * f(k * (i as f64 + 0.5)))
                .sum()
        };
        part(f64::sin).hypot(part(f64::cos))
    };
    // The first steps settle the stresses the first state does not have.
    run(&mut cpu, 200);
    let before = strength(&mut cpu);
    run(&mut cpu, 1000);
    let after = strength(&mut cpu);
    let found = (before / after).ln() / (k * k * 1000.0);
    assert!(off(found, nu) < 0.003, "{found} for {nu}");
}

/// Between a still wall and one that moves the speed grows evenly, also
/// across the seams of a finer box between them, whose edges bend it a
/// little (`tank.rs`, seams).
#[test]
fn the_flow_between_two_walls_is_even() {
    const N: usize = 12;
    let u = 0.04;
    let sides = || {
        [
            [Side::Periodic, Side::Periodic],
            [Side::still(), moving([u, 0.0, 0.0])],
            [Side::Periodic, Side::Periodic],
        ]
    };
    for boxes in [vec![], vec![([3, 3, 3], [9, 9, 9])]] {
        let refined = !boxes.is_empty();
        let limit = if refined { 0.005 } else { 0.0005 };
        let tank = Tank::new(&Layout {
            boxes,
            ..single(
                [N; 3],
                sides(),
                // In the finest cells.
                if refined { 0.2 } else { 0.1 },
                &empty,
                Start::Uniform([0.0; 3]),
            )
        })
        .expect("a tank");
        let mut cpu = Cpu::new(&tank, 1);
        // The slowest part of the start dies away as exp(-nu (pi / N)^2 t),
        // with the outer cells' viscosity of 0.1 in both: to 1e-6 here, 500
        // times under the narrower limit.
        run(&mut cpu, 2000);
        for index in 0..tank.levels.len() {
            let level = &tank.levels[index];
            let grid = level.grid(tank.origin);
            let flow = cpu.now(index).expect("a flow");
            for (cell, m) in flow.iter().enumerate() {
                let here = grid.cell_coords(cell);
                if level.kinds[level.place(here)] == mitcad_flow::tank::SKIP {
                    continue;
                }
                let exact = u * grid.cell_centre(here)[1] / N as f64;
                assert!(
                    (f64::from(m[1]) - exact).abs() < limit * u,
                    "box {index}, cell {here:?}: {} for {exact}",
                    m[1]
                );
            }
        }
    }
}

/// Undisturbed air stays so through three boxes, whatever the sides.
#[test]
fn an_even_wind_stays_even_through_the_boxes() {
    let wind = [0.05, 0.01, -0.02];
    let far = || Side::Far(wind);
    let tank = Tank::new(&Layout {
        boxes: vec![([3, 3, 3], [11, 9, 9]), ([4, 3, 3], [10, 9, 9])],
        ..single(
            [14, 12, 12],
            [[far(), Side::Outlet], [far(), far()], [far(), far()]],
            0.02,
            &empty,
            Start::Uniform(wind),
        )
    })
    .expect("a tank");
    let mut cpu = Cpu::new(&tank, 2);
    run(&mut cpu, 40);
    for index in 0..3 {
        let level = &tank.levels[index];
        let grid = level.grid(tank.origin);
        for (cell, m) in cpu.now(index).expect("a flow").iter().enumerate() {
            if level.kinds[level.place(grid.cell_coords(cell))] == mitcad_flow::tank::SKIP {
                continue;
            }
            assert!(m[0].abs() < 3e-5, "box {index}: density {}", m[0]);
            for d in 0..3 {
                assert!(
                    (f64::from(m[d + 1]) - wind[d]).abs() < 1e-5,
                    "box {index}: {m:?}"
                );
            }
        }
    }
}

/// What the fluid loses the body gets: the force is the change of the
/// fluid's momentum, step by step.
#[test]
fn the_force_is_the_momentum_the_fluid_loses() {
    let body = sphere(7.3, [10.2, 9.7, 10.4]);
    let bodies = |grid: &mitcad_voxel::VoxelGrid| cuts(grid, std::slice::from_ref(&body));
    let start = Start::Uniform([0.05, 0.0, 0.01]);
    let tank = Tank::new(&single([20; 3], periodic(), 0.02, &bodies, start)).expect("a tank");
    let mut cpu = Cpu::new(&tank, 2);
    run(&mut cpu, 30);
    for _ in 0..3 {
        let force = run(&mut cpu, 1)[0].force;
        let before = momentum(&cpu.now(0).expect("a flow"));
        run(&mut cpu, 1);
        let after = momentum(&cpu.now(0).expect("a flow"));
        assert!(force[0] > 0.0);
        for d in 0..3 {
            let lost = before[d] - after[d];
            assert!(
                (lost - force[d]).abs() < 0.01 * force[0],
                "axis {d}: lost {lost}, force {}",
                force[d]
            );
        }
    }
}

/// The number of threads changes nothing, not even the last bit.
#[test]
fn the_flow_does_not_depend_on_the_threads() {
    let body = block([20.3, 14.1, 14.6], [27.9, 21.8, 22.2]);
    let bodies = |grid: &mitcad_voxel::VoxelGrid| cuts(grid, std::slice::from_ref(&body));
    let wind = [0.05, 0.0, 0.0];
    let far = || Side::Far(wind);
    let flows: Vec<(Vec<Macro>, Vec<Sample>)> = [1, 5]
        .into_iter()
        .map(|threads| {
            let tank = Tank::new(&single(
                [60, 36, 40],
                [[far(), Side::Outlet], [far(), far()], [far(), far()]],
                0.01,
                &bodies,
                Start::Uniform(wind),
            ))
            .expect("a tank");
            let mut cpu = Cpu::new(&tank, threads);
            let samples = run(&mut cpu, 25);
            (cpu.now(0).expect("a flow"), samples)
        })
        .collect();
    assert!(flows[0].0 == flows[1].0);
    assert_eq!(flows[0].1, flows[1].1);
}

/// The cells are stepped eight at a time, and a cell's flow is the same to
/// the last bit wherever it lies among them: beside a wall, inside the body
/// or at the end of a row that is no multiple of eight long.
#[test]
fn the_flow_does_not_depend_on_a_cells_place_in_its_row() {
    const N: [usize; 3] = [21, 12, 10];
    let flow = |along: usize| -> (Vec<Macro>, Vec<[f64; 3]>) {
        let from = along as f64;
        let body = block([3.25 + from, 3.25, 3.25], [8.75 + from, 7.75, 6.75]);
        let bodies = |grid: &mitcad_voxel::VoxelGrid| cuts(grid, std::slice::from_ref(&body));
        let start = Start::Uniform([0.05, 0.01, 0.0]);
        let tank = Tank::new(&single(N, periodic(), 0.03, &bodies, start)).expect("a tank");
        let mut cpu = Cpu::new(&tank, 1);
        let samples = run(&mut cpu, 25);
        (
            cpu.now(0).expect("a flow"),
            samples.iter().map(|s| s.force).collect(),
        )
    };
    let (still, force) = flow(0);
    assert!(force[24][0] > 0.0);
    for along in [3, 7, 11] {
        let (moved, moved_force) = flow(along);
        assert_eq!(force, moved_force, "{along} cells on");
        for (cell, m) in still.iter().enumerate() {
            let (x, rest) = (cell % N[0], cell - cell % N[0]);
            assert_eq!(
                *m,
                moved[rest + (x + along) % N[0]],
                "cell {cell}, {along} cells on"
            );
        }
    }
}

/// A plate thinner than a cell still stops the flow on both sides.
#[test]
fn a_plate_thinner_than_a_cell_is_seen() {
    let body = block([10.05, 6.0, 6.0], [10.25, 14.0, 14.0]);
    let bodies = |grid: &mitcad_voxel::VoxelGrid| cuts(grid, std::slice::from_ref(&body));
    let start = Start::Uniform([0.03, 0.0, 0.0]);
    let tank = Tank::new(&single([20; 3], periodic(), 0.05, &bodies, start)).expect("a tank");
    let mut cpu = Cpu::new(&tank, 1);
    let samples = run(&mut cpu, 60);
    assert!(samples[59].force[0] > 0.0);
    let flow = cpu.now(0).expect("a flow");
    let grid = tank.levels[0].grid(tank.origin);
    for x in [9, 10] {
        let through = flow[grid.cell_index([x, 10, 10])][1];
        assert!(through.abs() < 0.006, "at {x}: {through}");
    }
}
