// SPDX-License-Identifier: MIT
//! The GPU backend against the CPU backend (mitcad#1335 section 15, criterion
//! 4; mitcad#3282): on the same mesh and solver tolerance the displacements
//! differ by at most 1e-6 of the largest. Phase 1's cantilever, a Poisson
//! system over several multigrid levels, and topology optimisation's voxel
//! system with a warm start. The GPU is asked for explicitly
//! (`ComputeChoice::Gpu`: a software adapter when the machine has no hardware
//! one), so a solve that succeeds ran on it.
//!
//! Whether a comparison runs, is skipped or fails follows
//! `mitcad_fea::test_gpu` (mitcad#5694): a machine with no GPU adapter at
//! all (not even a software one) skips the comparisons and says so, unless
//! `MITCAD_FEA_REQUIRE_GPU` is set; with it set to `hardware` an adapter
//! emulated on the CPU fails them too; a GPU that is there but cannot be
//! used (its device refused, its kernels not compiling) fails them, also
//! when a software adapter could take its place. The choice's rules (the
//! preference, the size threshold) are tested without a GPU. The ctest
//! `core.fea_gpu` (mitcad#3882, `core/fea/gpu-check.cmake`) runs these and
//! core.tetmesh's comparison with `MITCAD_FEA_REQUIRE_GPU` set where the
//! variable is set or a Vulkan driver is found, so that on a machine meant
//! to have an adapter a lost one fails rather than skips, and each
//! comparison appends its row (the adapter, its type, the largest relative
//! difference) to the record `MITCAD_FEA_GPU_RECORD` names; that test keeps
//! to the machine of the run, as the build cluster's nodes have no Vulkan
//! driver. Each solution names its device (the adapter with its graphics
//! interface), which the comparison checks. What a GPU does that cannot
//! hold a system is in `faults` (mitcad#7295).

use crate::support;

#[cfg(feature = "gpu")]
mod faults;

use std::sync::atomic::AtomicBool;

use mitcad_fea::compute::{self, Precision};
use mitcad_fea::solver::{Prepared, prepare};
use mitcad_fea::sparse::CsrMatrix;
use mitcad_fea::test_gpu::{self, Adapters, Comparison, Decision, GpuRequirement};
use mitcad_fea::voxel::{VoxelGrid, VoxelSolver, VoxelSystem};
use mitcad_fea::{
    BodySetup, ComputeChoice, Control, FeaError, GpuFailure, Load, LoadKind, Material, Mesh,
    Selection, SolverChoice, SolverSettings, StaticProblem, Support, SupportKind, Target,
    solve_static,
};
use support::block;

/// The GPU's name, or none (with the reason printed) when the comparison
/// is skipped; a GPU the backend cannot use, or an adapter the requirement
/// does not accept, fails the test (`test_gpu::decide`).
fn gpu() -> Option<String> {
    match test_gpu::decide(GpuRequirement::from_env(), &Adapters::found()) {
        Ok(Decision::Run(name)) => {
            eprintln!("GPU backend on {name}");
            Some(name)
        }
        Ok(Decision::Skip(why)) => {
            eprintln!("{why}");
            None
        }
        Err(why) => panic!("{why}"),
    }
}

/// Appends a comparison's row to the record (`MITCAD_FEA_GPU_RECORD`),
/// before its result is asserted.
fn record(name: &str, device: &str, size: String, difference: f64) {
    let hardware = compute::gpu_device(false);
    test_gpu::record(&Comparison {
        name,
        device,
        adapter_type: test_gpu::adapter_type(device, hardware.as_deref()),
        size,
        difference,
    })
    .expect("the GPU comparison's record is written");
}

fn settings(compute: ComputeChoice) -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Iterative,
        tolerance: 1e-12,
        compute,
        ..SolverSettings::default()
    }
}

fn steel() -> Material {
    Material {
        name: "Steel".to_string(),
        youngs_modulus: Some(210_000.0),
        poisson_ratio: Some(0.3),
        density: Some(7.85e-9),
        yield_strength: Some(250.0),
    }
}

fn problem(mesh: Mesh) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Body".to_string(),
            material: 0,
        }],
        materials: vec![steel()],
        ..StaticProblem::default()
    }
}

fn support(faces: &[u32], kind: SupportKind) -> Support {
    Support {
        name: "Support".to_string(),
        selection: Selection::faces(faces),
        kind,
    }
}

/// Solves `setup` on the CPU and on the GPU with the iterative solver at
/// the same tolerance and compares the displacements (criterion 4).
fn compare(setup: &StaticProblem, what: &str) {
    let cpu = solve_static(setup, &settings(ComputeChoice::Cpu), &Control::none()).expect("CPU");
    let gpu = solve_static(setup, &settings(ComputeChoice::Gpu), &Control::none()).expect("GPU");
    // Each solution names its device (mitcad#3882): the adapter with its
    // graphics interface, as the backend names it.
    assert_eq!(cpu.device, "CPU");
    assert_eq!(Some(&gpu.device), compute::gpu_device(true).as_ref());
    assert!(gpu.device.ends_with(')'), "{}", gpu.device);
    assert_eq!(cpu.cases.len(), gpu.cases.len());
    assert!(!cpu.cases.is_empty(), "{what}: no case solved");
    for (a, b) in cpu.cases.iter().zip(&gpu.cases) {
        let difference = test_gpu::relative_difference(&a.displacement, &b.displacement);
        eprintln!(
            "{what}: {} unknowns, CPU {} iterations, GPU {} inner iterations, difference {difference:.2e}",
            cpu.dofs, a.iterations, b.iterations
        );
        record(
            what,
            &gpu.device,
            format!("{} unknowns", cpu.dofs),
            difference,
        );
        assert!(difference <= test_gpu::LIMIT, "{what}: {difference:e}");
        assert!(b.iterations > 0);
    }
}

/// A cantilever of phase 1's verification (fixed wall, a force on the
/// tip), fine enough for a multigrid level above the coarsest.
#[test]
fn cantilever_on_the_gpu_matches_the_cpu() {
    if gpu().is_none() {
        return;
    }
    let mut setup = problem(block([100.0, 10.0, 10.0], [24, 4, 4]));
    setup.supports = vec![support(&[0], SupportKind::Fixed)];
    setup.loads = vec![Load {
        name: "Tip".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -100.0],
        },
    }];
    compare(&setup, "cantilever");
}

/// The stress as well, at the solver's own tolerance: the largest is the
/// CPU's within 0.01 %, the accuracy a stress is shown with.
#[test]
fn the_stress_at_the_default_tolerance_matches_the_cpu() {
    if gpu().is_none() {
        return;
    }
    let mut setup = problem(block([100.0, 10.0, 10.0], [24, 4, 4]));
    setup.supports = vec![support(&[0], SupportKind::Fixed)];
    setup.loads = vec![Load {
        name: "Tip".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -100.0],
        },
    }];
    let largest = |compute: ComputeChoice| {
        let usual = SolverSettings {
            choice: SolverChoice::Iterative,
            compute,
            ..SolverSettings::default()
        };
        let solution = solve_static(&setup, &usual, &Control::none()).expect("solves");
        let stress = solution.cases[0].nodal_stress(&setup.mesh);
        stress.iter().map(|s| s.von_mises()).fold(0.0, f64::max)
    };
    let (cpu, gpu) = (largest(ComputeChoice::Cpu), largest(ComputeChoice::Gpu));
    assert!((gpu - cpu).abs() <= 1e-4 * cpu, "{gpu} for {cpu}");
}

/// The seven-point Laplacian of a `k³` grid (the boundary held).
fn poisson(k: usize) -> CsrMatrix {
    let index = |i: usize, j: usize, l: usize| i + k * (j + k * l);
    let mut rows = Vec::with_capacity(k * k * k);
    for l in 0..k {
        for j in 0..k {
            for i in 0..k {
                let mut row = vec![index(i, j, l)];
                if i > 0 {
                    row.push(index(i - 1, j, l));
                }
                if i + 1 < k {
                    row.push(index(i + 1, j, l));
                }
                if j > 0 {
                    row.push(index(i, j - 1, l));
                }
                if j + 1 < k {
                    row.push(index(i, j + 1, l));
                }
                if l > 0 {
                    row.push(index(i, j, l - 1));
                }
                if l + 1 < k {
                    row.push(index(i, j, l + 1));
                }
                row.sort_unstable();
                rows.push(row);
            }
        }
    }
    let mut a = CsrMatrix::from_pattern(rows);
    for row in 0..a.n {
        for entry in a.row_start[row]..a.row_start[row + 1] {
            a.vals[entry] = if a.cols[entry] == row { 6.0 } else { -1.0 };
        }
    }
    a
}

/// A scalar system over several multigrid levels: the GPU's V-cycle on
/// every level, the device named, the residual reached in f64.
#[test]
fn poisson_on_the_gpu_matches_the_cpu() {
    let Some(name) = gpu() else {
        return;
    };
    let a = poisson(30);
    let n = a.n;
    let b: Vec<f64> = (0..n).map(|i| 1.0 + (i % 7) as f64).collect();
    let label = |number: usize| (number, 0);
    let cpu = prepare(
        a.clone(),
        &settings(ComputeChoice::Cpu),
        &Control::none(),
        &label,
    )
    .expect("CPU");
    let gpu = prepare(
        a.clone(),
        &settings(ComputeChoice::Gpu),
        &Control::none(),
        &label,
    )
    .expect("GPU");
    assert_eq!(cpu.device(), "CPU");
    assert_eq!(gpu.device(), name);
    let Prepared::Iterative(pcg) = &gpu else {
        panic!("the iterative solver was asked for");
    };
    assert!(pcg.levels() >= 2, "levels {}", pcg.levels());
    assert_eq!(pcg.precision(), Precision::Single);
    let (x_cpu, _) = cpu.solve(&b, &Control::none()).expect("CPU solves");
    let (x_gpu, iterations) = gpu.solve(&b, &Control::none()).expect("GPU solves");
    let mut r = vec![0.0; n];
    a.mul(&x_gpu, &mut r);
    let residual = r
        .iter()
        .zip(&b)
        .map(|(ax, b)| (b - ax) * (b - ax))
        .sum::<f64>()
        .sqrt()
        / b.iter().map(|b| b * b).sum::<f64>().sqrt();
    assert!(residual <= 1e-10, "residual {residual:e}");
    let values = |x: &[f64]| -> Vec<[f64; 1]> { x.iter().map(|v| [*v]).collect() };
    let difference = test_gpu::relative_difference(&values(&x_cpu), &values(&x_gpu));
    eprintln!("Poisson: {iterations} inner iterations, difference {difference:.2e}");
    record("Poisson", &name, format!("{n} unknowns"), difference);
    assert!(difference <= test_gpu::LIMIT, "Poisson: {difference:e}");
    // A multigrid cycle keeps the inner iterations few.
    assert!(iterations < 400, "{iterations} inner iterations");
    // Cancelled: stops.
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        gpu.solve(&b, &Control::none().with_cancel(&cancelled)),
        Err(FeaError::Cancelled)
    );
}

/// Several solves at once on one device, each on a thread of its own (the
/// device is opened once in a process and shared).
/// Each reads the device many times; a mapping whose answer another
/// thread's poll had taken was once a stopped GPU (seen on DX12).
#[test]
fn solves_at_once_share_the_gpu() {
    if gpu().is_none() {
        return;
    }
    let a = poisson(6);
    let label = |number: usize| (number, 0);
    let choice = settings(ComputeChoice::Gpu);
    std::thread::scope(|scope| {
        for thread in 0..4 {
            let (a, choice) = (&a, &choice);
            scope.spawn(move || {
                let solver = prepare(a.clone(), choice, &Control::none(), &label).expect("GPU");
                for round in 0..10 {
                    let b: Vec<f64> = (0..a.n)
                        .map(|i| 1.0 + ((i + thread + round) % 7) as f64)
                        .collect();
                    let (x, _) = solver
                        .solve(&b, &Control::none())
                        .unwrap_or_else(|e| panic!("thread {thread}, solve {round}: {e:?}"));
                    let mut ax = vec![0.0; a.n];
                    a.mul(&x, &mut ax);
                    for (ax, b) in ax.iter().zip(&b) {
                        assert!((ax - b).abs() < 1e-8, "{ax} for {b}");
                    }
                }
            });
        }
    });
}

/// A voxel cantilever: the left face held, a load down along the right
/// face's lower edge, voxels of varying factors (SIMP's densities).
fn voxel_cantilever(shift: f64) -> (VoxelSystem, Vec<f64>) {
    let grid = VoxelGrid {
        cells: [24, 8, 6],
        size: 1.0,
    };
    let factors: Vec<f64> = (0..grid.cell_count())
        .map(|c| 1e-3 + (1.0 - 1e-3) * (0.5 + 0.5 * ((c as f64 * 0.37 + shift).sin())).powi(3))
        .collect();
    let mut held = vec![[false; 3]; grid.node_count()];
    for k in 0..=grid.cells[2] {
        for j in 0..=grid.cells[1] {
            held[grid.node([0, j, k])] = [true; 3];
        }
    }
    let system = VoxelSystem::new(grid, 1.0, 0.3, factors, &held).expect("a valid grid");
    let mut forces = vec![0.0; system.dofs()];
    for j in 0..=grid.cells[1] {
        forces[3 * grid.node([grid.cells[0], j, 0]) + 2] = -1.0;
    }
    (system, forces)
}

/// Topology optimisation's matrix-free solver on the GPU against the CPU,
/// and a warm start from the previous solution after the factors change a
/// little.
#[test]
fn voxel_system_on_the_gpu_matches_the_cpu() {
    let Some(name) = gpu() else {
        return;
    };
    let (system, forces) = voxel_cantilever(0.0);
    let cpu = VoxelSolver::new(
        system.clone(),
        &settings(ComputeChoice::Cpu),
        &Control::none(),
    )
    .expect("CPU");
    let gpu =
        VoxelSolver::new(system, &settings(ComputeChoice::Gpu), &Control::none()).expect("GPU");
    assert_eq!(cpu.device(), "CPU");
    assert_eq!(gpu.device(), name);
    let dofs = gpu.system().dofs();
    let (u_cpu, cpu_iterations) = cpu.solve(&forces, None, &Control::none()).expect("CPU");
    let (u_gpu, gpu_iterations) = gpu.solve(&forces, None, &Control::none()).expect("GPU");
    let as_points =
        |u: &[f64]| -> Vec<[f64; 3]> { u.chunks(3).map(|c| [c[0], c[1], c[2]]).collect() };
    let difference = test_gpu::relative_difference(&as_points(&u_cpu), &as_points(&u_gpu));
    eprintln!(
        "voxels: CPU {cpu_iterations} iterations, GPU {gpu_iterations} inner iterations, difference {difference:.2e}"
    );
    record("voxels", &name, format!("{dofs} unknowns"), difference);
    assert!(difference <= test_gpu::LIMIT, "{difference:e}");
    // Held displacements stay zero.
    for (dof, value) in u_gpu.iter().enumerate() {
        if gpu.system().is_held(dof) {
            assert_eq!(*value, 0.0);
        }
    }
    // The next iteration's factors, from the last solution.
    let (next, forces) = voxel_cantilever(0.05);
    let gpu = VoxelSolver::new(
        next.clone(),
        &settings(ComputeChoice::Gpu),
        &Control::none(),
    )
    .expect("GPU");
    let cpu = VoxelSolver::new(next, &settings(ComputeChoice::Cpu), &Control::none()).expect("CPU");
    let (cold, _) = cpu.solve(&forces, None, &Control::none()).expect("CPU");
    let (warm, _) = gpu
        .solve(&forces, Some(&u_gpu), &Control::none())
        .expect("GPU");
    let difference = test_gpu::relative_difference(&as_points(&cold), &as_points(&warm));
    record(
        "voxels, warm start",
        &name,
        format!("{dofs} unknowns"),
        difference,
    );
    assert!(difference <= test_gpu::LIMIT, "warm start: {difference:e}");
}

/// The choice without a GPU: the preference turned off refuses the GPU
/// when it is asked for and keeps the automatic choice on the CPU; small
/// systems stay on the CPU.
#[test]
fn the_preference_and_the_size_keep_the_cpu() {
    let a = poisson(12);
    let label = |number: usize| (number, 0);
    let off = Control::none().with_gpu(false);
    assert!(!off.gpu_allowed());
    match prepare(a.clone(), &settings(ComputeChoice::Gpu), &off, &label) {
        Err(FeaError::Gpu(GpuFailure::Unavailable)) => {}
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("the GPU was used against the preference"),
    }
    // Large enough for the GPU, so that only the preference keeps it on the
    // CPU (on a machine with a hardware GPU; without one it always is).
    assert_eq!(
        compute::select(mitcad_fea::GPU_MIN_DOFS, ComputeChoice::Auto, &off)
            .expect("a backend")
            .device(),
        "CPU"
    );
    assert!(a.n < mitcad_fea::GPU_MIN_DOFS);
    let prepared =
        prepare(a, &settings(ComputeChoice::Auto), &Control::none(), &label).expect("CPU");
    assert_eq!(prepared.device(), "CPU");
    assert_eq!(prepared.gpu_full(), None);
    assert_eq!(
        compute::select(10, ComputeChoice::Auto, &Control::none())
            .expect("a backend")
            .device(),
        "CPU"
    );
    // The CPU asked for, or the preference off, never tries a GPU, so none
    // is told as too small (mitcad#7295) and none is opened (mitcad#7746): the
    // faults planned for the opening and the first buffer are not met.
    #[cfg(feature = "gpu")]
    {
        let planned = mitcad_gpu::testing::plan(true, "memory:open,memory:fea_rows,memory:cpu");
        for (choice, control) in [
            (ComputeChoice::Cpu, Control::none()),
            (ComputeChoice::Auto, off),
        ] {
            let prepared =
                prepare(poisson(6), &settings(choice), &control, &label).expect("the CPU");
            assert_eq!(prepared.device(), "CPU");
            assert_eq!(prepared.gpu_full(), None);
        }
        assert_eq!(planned.left(), 3);
        // Allowed, it asks for one; with none to open the CPU solves.
        let on = settings(ComputeChoice::Auto);
        let prepared = prepare(poisson(6), &on, &Control::none(), &label).expect("the CPU");
        assert_eq!(prepared.device(), "CPU");
        assert_eq!(prepared.gpu_full(), None);
        assert_eq!(planned.left(), 2);
    }
}

/// A buffer of more than one part (mitcad#7364) holds its contents from the
/// first byte to the last, padded with zeros to a whole word.
#[cfg(feature = "gpu")]
#[test]
fn a_buffer_filled_in_parts_holds_its_contents() {
    use mitcad_gpu::{bytemuck, wgpu};

    if gpu().is_none() {
        return;
    }
    let (device, ()) = mitcad_gpu::open("test", true, |_| true, |_| Ok(())).expect("opened again");
    // Twenty MiB and half a word.
    let count = 5 << 20;
    let mut values: Vec<f32> = (0..count).map(|k| (k % 1000) as f32).collect();
    values.push(f32::from_le_bytes([1, 2, 3, 4]));
    let contents: &[u8] = bytemuck::cast_slice(&values);
    let filled = device
        .filled(
            "test_filled",
            &contents[..contents.len() - 2],
            wgpu::BufferUsages::COPY_SRC,
        )
        .expect("filled");
    let bytes = contents.len() as u64;
    assert_eq!(filled.size(), bytes);
    let staging = device
        .buffer(&wgpu::BufferDescriptor {
            label: Some("test_read"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
        .expect("made");
    device
        .submit("test_read", |encoder| {
            encoder.copy_buffer_to_buffer(&filled, 0, &staging, 0, bytes);
        })
        .expect("submitted");
    let read = device.read(&staging, bytes).expect("read");
    assert_eq!(read.len(), values.len());
    assert!((0..count).all(|k| read[k] == values[k]));
    assert_eq!(read[count].to_le_bytes(), [1, 2, 0, 0]);
}
