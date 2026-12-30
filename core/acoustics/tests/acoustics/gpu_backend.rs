// SPDX-License-Identifier: MIT
//! The products on the GPU against the CPU's and the matrix (D2): within
//! 0.05 dB. `MITCAD_FEA_REQUIRE_GPU` decides as for the other solvers:
//! `hardware` requires a hardware GPU, `0` skips the case, any other value
//! requires some adapter, one emulated on the CPU counting; unset, it runs
//! where an adapter is.

use mitcad_acoustics::radiation::{gpu_device, gpu_failure};
use mitcad_acoustics::{Compute, Method, Symmetry};

use crate::meshes::capped_sphere;
use crate::radiation::{apart, around, by, cap};
use crate::sphere::{FALSE, problem, solve};

#[test]
fn the_gpu_gives_what_the_cpu_does() {
    let required = std::env::var("MITCAD_FEA_REQUIRE_GPU").unwrap_or_default();
    if required == "0" {
        eprintln!("skipped: MITCAD_FEA_REQUIRE_GPU is 0");
        return;
    }
    let hardware = gpu_device(false);
    if required == "hardware" {
        assert!(hardware.is_some(), "no hardware GPU: {:?}", gpu_failure());
    }
    let Some(name) = gpu_device(true) else {
        assert!(required.is_empty(), "no GPU: {:?}", gpu_failure());
        eprintln!("skipped: no GPU on this machine");
        return;
    };
    let waves = [1.0, FALSE[1], FALSE[2]];
    let mut problem = problem(capped_sphere(0.6, 0.16), vec![cap()], &waves, around());
    for symmetry in [Symmetry::None, Symmetry::Find] {
        problem.symmetry = symmetry;
        let gpu = solve(&problem, &by(Method::Iterative, Compute::Gpu));
        for other in [Method::Iterative, Method::Direct] {
            let cpu = solve(&problem, &by(other, Compute::Cpu));
            for (a, b) in gpu.solved.iter().zip(&cpu.solved) {
                let off = apart(a, b);
                eprintln!("{name}: {:.0} Hz, {other:?}: {off:.5} dB", a.frequency);
                assert!(off < 0.05, "{} Hz, {other:?}: {off} dB", a.frequency);
                assert_eq!(a.device, name);
            }
        }
    }
}
