// SPDX-License-Identifier: MIT
//! The GPU against the CPU on an adapter, an emulation too; the ctest
//! `core.flow_gpu` runs these with `MITCAD_FEA_REQUIRE_GPU` set, which
//! fails them where no adapter opens instead of skipping: `hardware` asks
//! for a hardware GPU, `0` skips them, any other value takes any adapter.

#![cfg(feature = "gpu")]

use mitcad_flow::cpu::Cpu;
use mitcad_flow::gpu::{Gpu, any, hardware};
use mitcad_flow::{Backend, Sample, Tunnel};

use crate::common::{off, sphere, wind};

/// Both backends step the same tank: a sphere in four boxes over the
/// ground, so every kind of step runs.
#[test]
fn the_gpu_steps_as_the_cpu_does() {
    let required = std::env::var("MITCAD_FEA_REQUIRE_GPU").unwrap_or_default();
    let device = match required.as_str() {
        "0" => None,
        "hardware" => hardware(),
        _ => any(),
    };
    let Some(device) = device else {
        assert!(
            matches!(required.as_str(), "" | "0"),
            "no GPU opened though one is required ({required})"
        );
        println!("skipped: no GPU on this machine");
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
