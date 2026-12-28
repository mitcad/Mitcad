// SPDX-License-Identifier: MIT
//! A GPU that cannot hold a system (mitcad#7295, GitHub mitcad/Mitcad#2020):
//! the faults are planned (`mitcad_gpu::testing`), so they come whatever
//! memory the machine has free, and the buffer that fails is a rejected one
//! of the device's own. The automatic choice solves on the CPU and names the
//! GPU; nothing panics, and the same device takes the next solve.

use mitcad_gpu::testing;

use super::*;

fn label(number: usize) -> (usize, usize) {
    (number, 0)
}

/// Prepares `a` as `compute` chooses.
fn prepared(a: &CsrMatrix, compute: ComputeChoice) -> Result<Prepared, FeaError> {
    prepare(a.clone(), &settings(compute), &Control::none(), &label)
}

fn right_hand_side(n: usize) -> Vec<f64> {
    (0..n).map(|i| 1.0 + (i % 7) as f64).collect()
}

/// The largest difference of two solutions over the first one's largest
/// value.
fn difference(a: &[f64], b: &[f64]) -> f64 {
    let points = |x: &[f64]| -> Vec<[f64; 1]> { x.iter().map(|v| [*v]).collect() };
    test_gpu::relative_difference(&points(a), &points(b))
}

/// The next solve of the automatic choice runs on the GPU, as if there had
/// been no fault.
fn the_gpu_still_solves(a: &CsrMatrix, name: &str, reference: &[f64]) {
    let _any = testing::plan(true, "");
    let next = prepared(a, ComputeChoice::Auto).expect("the GPU again");
    assert_eq!(next.device(), name);
    assert_eq!(next.gpu_full(), None);
    let (x, _) = next
        .solve(&right_hand_side(a.n), &Control::none())
        .expect("the GPU solves");
    let off = difference(reference, &x);
    assert!(off <= test_gpu::LIMIT, "{off:e}");
}

/// Each kind of buffer of the sparse system refused for its memory, the
/// first ones and one after others were made: the CPU solves in the GPU's
/// place, to the CPU's own solution.
#[test]
fn a_full_gpu_hands_a_sparse_system_to_the_cpu() {
    let Some(name) = gpu() else {
        return;
    };
    let a = poisson(12);
    let b = right_hand_side(a.n);
    let cpu = prepared(&a, ComputeChoice::Cpu).expect("CPU");
    assert_eq!(cpu.gpu_full(), None);
    let (reference, _) = cpu.solve(&b, &Control::none()).expect("CPU solves");
    for fault in [
        "memory:fea_columns",
        "memory:fea_values",
        // The restriction's, after the level's matrix and prolongator.
        "memory:fea_values:2",
        "memory:fea_params",
        "memory:fea_params:5",
        "memory:fea_x",
        "memory:fea_read_x",
    ] {
        let planned = testing::plan(true, fault);
        let fallen = prepared(&a, ComputeChoice::Auto).unwrap_or_else(|e| panic!("{fault}: {e}"));
        assert_eq!(planned.left(), 0, "{fault} was not met");
        assert_eq!(fallen.device(), "CPU", "{fault}");
        assert_eq!(fallen.gpu_full().as_ref(), Some(&name), "{fault}");
        let (x, _) = fallen.solve(&b, &Control::none()).expect("the CPU solves");
        let off = difference(&reference, &x);
        assert!(off <= test_gpu::LIMIT, "{fault}: {off:e}");
    }
    the_gpu_still_solves(&a, &name, &reference);
}

/// The CPU has no room either: one error in words, once, and the next solve
/// works.
#[test]
fn neither_the_gpu_nor_the_cpu_holds_the_system() {
    let Some(name) = gpu() else {
        return;
    };
    let a = poisson(12);
    let planned = testing::plan(true, "memory:fea_values,memory:cpu");
    let Err(error) = prepared(&a, ComputeChoice::Auto) else {
        panic!("nothing had room for it");
    };
    assert_eq!(error, FeaError::Gpu(GpuFailure::NeitherFits));
    assert_eq!(
        error.to_string(),
        "the model fits neither in the GPU's memory nor in the computer's free memory"
    );
    assert_eq!(planned.left(), 0);
    drop(planned);
    let cpu = prepared(&a, ComputeChoice::Cpu).expect("CPU");
    let (reference, _) = cpu
        .solve(&right_hand_side(a.n), &Control::none())
        .expect("CPU solves");
    the_gpu_still_solves(&a, &name, &reference);
}

/// A buffer refused for another reason than its memory is a fault of the
/// device: no CPU in its place, the device's own words for the log, and
/// none of them in the message. A GPU asked for by name is never replaced.
#[test]
fn a_refused_buffer_is_no_full_memory() {
    let Some(name) = gpu() else {
        return;
    };
    let a = poisson(12);
    let planned = testing::plan(true, "validation:fea_values");
    let Err(error) = prepared(&a, ComputeChoice::Auto) else {
        panic!("a refused buffer was passed over");
    };
    assert_eq!(planned.left(), 0);
    let FeaError::Gpu(GpuFailure::Stopped(why)) = &error else {
        panic!("{error:?}");
    };
    assert!(why.contains("fea_values"), "{why}");
    assert!(!error.to_string().contains("fea_"), "{error}");
    drop(planned);
    let planned = testing::plan(true, "memory:fea_values");
    let Err(error) = prepared(&a, ComputeChoice::Gpu) else {
        panic!("the GPU asked for was full");
    };
    assert_eq!(error, FeaError::Gpu(GpuFailure::TooLarge));
    assert_eq!(planned.left(), 0);
    drop(planned);
    let cpu = prepared(&a, ComputeChoice::Cpu).expect("CPU");
    let (reference, _) = cpu
        .solve(&right_hand_side(a.n), &Control::none())
        .expect("CPU solves");
    the_gpu_still_solves(&a, &name, &reference);
}

/// The voxel system the same way: full, refused, and on the GPU again.
#[test]
fn a_full_gpu_hands_a_voxel_system_to_the_cpu() {
    let Some(name) = gpu() else {
        return;
    };
    let (system, forces) = voxel_cantilever(0.0);
    let solver = |compute| VoxelSolver::new(system.clone(), &settings(compute), &Control::none());
    let solve = |solver: &VoxelSolver| {
        solver
            .solve(&forces, None, &Control::none())
            .expect("solves")
            .0
    };
    let reference = solve(&solver(ComputeChoice::Cpu).expect("CPU"));
    for fault in ["memory:fea_factors", "memory:fea_params:1", "memory:fea_q"] {
        let planned = testing::plan(true, fault);
        let fallen = solver(ComputeChoice::Auto).unwrap_or_else(|e| panic!("{fault}: {e}"));
        assert_eq!(planned.left(), 0, "{fault} was not met");
        assert_eq!(fallen.device(), "CPU");
        assert_eq!(fallen.gpu_full(), Some(name.as_str()));
        let off = difference(&reference, &solve(&fallen));
        assert!(off <= test_gpu::LIMIT, "{fault}: {off:e}");
    }
    let planned = testing::plan(true, "memory:fea_held,memory:cpu");
    assert_eq!(
        solver(ComputeChoice::Auto).err(),
        Some(FeaError::Gpu(GpuFailure::NeitherFits))
    );
    drop(planned);
    let planned = testing::plan(true, "validation:fea_element");
    assert!(matches!(
        solver(ComputeChoice::Auto).err(),
        Some(FeaError::Gpu(GpuFailure::Stopped(_)))
    ));
    drop(planned);
    let _any = testing::plan(true, "");
    let next = solver(ComputeChoice::Auto).expect("the GPU again");
    assert_eq!(next.device(), name);
    assert_eq!(next.gpu_full(), None);
    let off = difference(&reference, &solve(&next));
    assert!(off <= test_gpu::LIMIT, "{off:e}");
}

/// A static study: its solution says which GPU was too small, and its
/// displacements are the CPU's.
#[test]
fn a_study_names_the_gpu_that_was_too_small() {
    let Some(name) = gpu() else {
        return;
    };
    let mut setup = problem(block([100.0, 10.0, 10.0], [12, 2, 2]));
    setup.supports = vec![support(&[0], SupportKind::Fixed)];
    setup.loads = vec![Load {
        name: "Tip".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -100.0],
        },
    }];
    let solved = |compute| solve_static(&setup, &settings(compute), &Control::none());
    let cpu = solved(ComputeChoice::Cpu).expect("CPU");
    let planned = testing::plan(true, "memory:fea_values");
    let fallen = solved(ComputeChoice::Auto).expect("the CPU in the GPU's place");
    assert_eq!(planned.left(), 0);
    assert_eq!(fallen.device, "CPU");
    assert_eq!(fallen.gpu_full, Some(name));
    let off =
        test_gpu::relative_difference(&cpu.cases[0].displacement, &fallen.cases[0].displacement);
    assert!(off <= test_gpu::LIMIT, "{off:e}");
}
