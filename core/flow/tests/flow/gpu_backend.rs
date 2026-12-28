// SPDX-License-Identifier: MIT
//! The GPU against the CPU on an adapter, an emulation too; the ctest
//! `core.flow_gpu` runs these with `MITCAD_FEA_REQUIRE_GPU` set, which
//! fails them where no adapter opens instead of skipping: `hardware` asks
//! for a hardware GPU, `0` skips them, any other value takes any adapter.

#![cfg(feature = "gpu")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_flow::backend::Heat;
use mitcad_flow::cpu::Cpu;
use mitcad_flow::gpu::{Gpu, Opened, any, hardware, warm_any, warm_hardware};
use mitcad_flow::heat::Push;
use mitcad_flow::{
    Backend, BodyHeat, CoolingProblem, FlowError, Opening, OpeningKind, Room, Sample, Tunnel,
};

use crate::common::{block, off, sphere, wind};
use crate::cooling::{body, problem};

type Opens = fn() -> Option<Arc<Opened>>;

/// The device to test on; none: skipped.
fn device(hardware: Opens, any: Opens) -> Option<Arc<Opened>> {
    let required = std::env::var("MITCAD_FEA_REQUIRE_GPU").unwrap_or_default();
    let device = match required.as_str() {
        "0" => None,
        "hardware" => hardware(),
        _ => any(),
    };
    if device.is_none() {
        assert!(
            matches!(required.as_str(), "" | "0"),
            "no GPU opened though one is required ({required})"
        );
        println!("skipped: no GPU on this machine");
    }
    device
}

/// Both backends step the same tank: a sphere in four boxes over the
/// ground, so every kind of step runs.
#[test]
fn the_gpu_steps_as_the_cpu_does() {
    let Some(device) = device(hardware, any) else {
        return;
    };
    let mut problem = wind(sphere(100.0, [0.0; 3]), 100.0, 300.0, 10.0);
    problem.ground = Some(30.0);
    let tank = Tunnel::new(&problem)
        .expect("a tunnel")
        .tank()
        .expect("a tank");
    let mut cpu = Cpu::new(&tank, 0);
    let mut gpu = Gpu::new(device, &tank).expect("the tank on the GPU");
    println!("on {}", gpu.device());
    // An odd number, so that both parities are read back.
    let (settle, steps) = (60, 61);
    let mut taken: [Vec<Sample>; 2] = Default::default();
    let backends: [&mut dyn Backend; 2] = [&mut cpu, &mut gpu];
    let mut flows = Vec::new();
    for (backend, samples) in backends.into_iter().zip(&mut taken) {
        backend.run(settle, false, samples).expect("steps");
        backend.restart_mean().expect("a new mean");
        backend.run(steps, true, samples).expect("steps");
        let read: Vec<_> = (0..tank.levels.len())
            .map(|k| {
                (
                    backend.now(k).expect("a flow"),
                    backend.mean(k).expect("a mean"),
                )
            })
            .collect();
        flows.push(read);
    }
    assert_eq!(taken[0].len(), taken[1].len());
    let largest = taken[0]
        .iter()
        .zip(&taken[1])
        .fold(0.0f64, |m, (a, b)| m.max(off(b.force[0], a.force[0])));
    println!("the drag differs by at most {:.4} %", 100.0 * largest);
    assert!(largest < 0.005);
    let size = taken[0][120].force[0];
    for (a, b) in taken[0].iter().zip(&taken[1]).skip(settle) {
        for d in 0..3 {
            assert!((a.force[d] - b.force[d]).abs() < 0.005 * size);
            assert!((a.torque[d] - b.torque[d]).abs() < 0.05 * size);
        }
    }
    for (k, (on_cpu, on_gpu)) in flows[0].iter().zip(&flows[1]).enumerate() {
        for (a, b) in [(&on_cpu.0, &on_gpu.0), (&on_cpu.1, &on_gpu.1)] {
            let largest = a
                .iter()
                .flatten()
                .zip(b.iter().flatten())
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            println!("box {k}: the flow differs by at most {largest:.1e}");
            assert!(largest < 2e-4, "box {k}: {largest}");
        }
    }
}

/// The heat too: a heated case with a vent and a fan, a warm block in it, in
/// still air, so every kind of heat step runs.
#[test]
fn the_gpu_steps_the_heat_as_the_cpu_does() {
    let Some(device) = device(warm_hardware, warm_any) else {
        return;
    };
    let mut case = block([0.0; 3], [80.0, 40.0, 40.0]);
    let faces = [case[8..10].to_vec(), case[10..12].to_vec()];
    case.extend(
        block([6.0; 3], [74.0, 34.0, 34.0])
            .into_iter()
            .map(|[a, b, c]| [a, c, b]),
    );
    let [near, far] = faces;
    let asked = CoolingProblem {
        openings: vec![
            Opening {
                face: far,
                kind: OpeningKind::Fan {
                    curve: vec![[0.0, 2.0], [0.001, 0.0]],
                    inward: false,
                },
            },
            Opening {
                face: near,
                kind: OpeningKind::Vent { open: 0.5 },
            },
        ],
        ..problem(
            vec![
                body(case, 0.2, 0.9, BodyHeat::None),
                body(
                    block([30.0, 14.0, 6.0], [50.0, 26.0, 14.0]),
                    200.0,
                    0.5,
                    BodyHeat::Power(2.0),
                ),
            ],
            4.0,
        )
    };
    let tank = Room::new(&asked, 1.0)
        .expect("a room")
        .warm_tank()
        .expect("a tank");
    let mut cpu = Cpu::warm(&tank, 0);
    let mut gpu = Gpu::warm(device, &tank).expect("the tank on the GPU");
    println!("on {}", gpu.device());
    let pushes = [
        Push {
            along: [0.0, 0.0, 2e-4],
            resistance: 0.0,
        },
        Push {
            along: [0.0; 3],
            resistance: 0.5,
        },
    ];
    let backends: [&mut dyn Heat; 2] = [&mut cpu, &mut gpu];
    let found = backends.map(|backend| {
        // Odd numbers, so that both parities are moved and read back.
        for steps in [5, 6, 5, 7] {
            backend.run(steps, false, &mut Vec::new()).expect("steps");
            let given = backend.exchanged().expect("the heat");
            let shifts = tank.shifts(&tank.balances(&given));
            backend.adjust(&shifts, &pushes).expect("a shift");
        }
        backend.restart_mean().expect("a new mean");
        backend.run(21, true, &mut Vec::new()).expect("steps");
        let balances = tank.balances(&backend.exchanged().expect("the heat"));
        let air = backend.zone_air().expect("the air");
        let read: Vec<_> = (0..tank.tank.levels.len())
            .map(|k| {
                (
                    backend.warm_now(k).expect("temperatures"),
                    backend.warm_mean(k).expect("their mean"),
                    backend.now(k).expect("a flow"),
                )
            })
            .collect();
        (balances, air, read)
    });
    let [
        (cpu_balances, cpu_air, cpu_read),
        (gpu_balances, gpu_air, gpu_read),
    ] = found;
    let warmest = cpu_balances.iter().fold(0.0f64, |m, b| m.max(b.highest));
    assert!(warmest > 1.0, "{warmest}");
    for (a, b) in cpu_balances.iter().zip(&gpu_balances) {
        assert!((a.mean - b.mean).abs() < 0.005 * warmest, "{a:?} {b:?}");
        assert!(
            (a.air - b.air).abs() < 0.01 * a.air.abs().max(1e-3),
            "{a:?} {b:?}"
        );
    }
    assert_eq!(cpu_air.len(), 2);
    let differ = |a: &[f32], b: &[f32]| -> f32 {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
    };
    for (a, b) in cpu_air.iter().zip(&gpu_air) {
        assert!(differ(a.as_flattened(), b.as_flattened()) < 2e-4);
    }
    for (k, (a, b)) in cpu_read.iter().zip(&gpu_read).enumerate() {
        let warm = differ(&a.0, &b.0).max(differ(&a.1, &b.1));
        let flow = differ(a.2.as_flattened(), b.2.as_flattened());
        println!("box {k}: {warm:.1e} K, the flow {flow:.1e}");
        assert!(f64::from(warm) < 0.01 * warmest, "box {k}: {warm}");
        assert!(flow < 2e-4, "box {k}: {flow}");
    }
}

/// A device whose memory is full, or that refuses a buffer, ends the
/// filling of the flow's and of the heat's first state with that error and no
/// panic, and takes the next solve (mitcad#7295).
#[test]
fn a_full_gpu_refuses_the_tank_and_takes_the_next() {
    use mitcad_gpu::testing;
    let Some(device) = device(warm_hardware, warm_any) else {
        return;
    };
    let cube = body(block([0.0; 3], [40.0; 3]), 200.0, 0.2, BodyHeat::Power(5.0));
    let tank = Room::new(&problem(vec![cube], 4.0), 1.0)
        .expect("a room")
        .warm_tank()
        .expect("a tank");
    for full in [
        "memory:flow_populations",
        "memory:flow_mean",
        "memory:flow_level:1",
        "memory:flow_heat:1",
        "memory:flow_lift",
    ] {
        let planned = testing::plan(false, full);
        let made = Gpu::warm(device.clone(), &tank).map(|_| ());
        assert_eq!(made, Err(FlowError::TooLarge), "{full}");
        assert_eq!(planned.left(), 0, "{full} was not met");
    }
    for refused in ["validation:flow_walls", "validation:flow_lift"] {
        let planned = testing::plan(false, refused);
        let made = Gpu::warm(device.clone(), &tank).map(|_| ());
        assert!(matches!(made, Err(FlowError::GpuStopped(_))), "{refused}");
        assert_eq!(planned.left(), 0, "{refused} was not met");
    }
    let mut next = Gpu::warm(device, &tank).expect("the GPU again");
    let mut samples = Vec::new();
    next.run(2, false, &mut samples).expect("two steps");
    assert_eq!(samples.len(), 2);
}

/// A cancel ends the filling of the heat's first state on the device, and the
/// steps between two submissions, and the device takes the next solve
/// (mitcad#7126).
#[test]
fn filling_the_gpu_with_heat_stops_and_frees_it_for_the_next_solve() {
    let Some(device) = device(warm_hardware, warm_any) else {
        return;
    };
    let cube = body(block([0.0; 3], [40.0; 3]), 200.0, 0.2, BodyHeat::Power(5.0));
    let tank = Room::new(&problem(vec![cube], 4.0), 1.0)
        .expect("a room")
        .warm_tank()
        .expect("a tank");
    let set = AtomicBool::new(true);
    let filled = Gpu::warm_until(device.clone(), &tank, Some(&set)).map(|_| ());
    assert_eq!(filled, Err(FlowError::Cancelled));
    // Stopped between two submissions, with whole steps.
    let flag = AtomicBool::new(false);
    let mut gpu = Gpu::warm_until(device.clone(), &tank, Some(&flag)).expect("the GPU filled");
    let mut samples = Vec::new();
    gpu.run(2, false, &mut samples).expect("two steps");
    flag.store(true, Ordering::Relaxed);
    assert_eq!(gpu.run(10, false, &mut samples), Err(FlowError::Cancelled));
    assert_eq!(samples.len(), 2);
    drop(gpu);
    let mut next = Gpu::warm(device, &tank).expect("the GPU again");
    next.run(2, false, &mut samples).expect("two steps again");
    assert_eq!(samples.len(), 4);
}
