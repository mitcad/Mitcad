// SPDX-License-Identifier: MIT
//! Compute backends of the iterative solvers (mitcad#1335 section 6,
//! mitcad#3282): the CPU backend, the reference, and the GPU backend
//! (`gpu`, wgpu's compute shaders over Vulkan, Metal and DX12; built with
//! the crate's feature `gpu`, on by default) behind one trait,
//! [`ComputeBackend`].
//!
//! A backend prepares the inner solves of a system: the sparse system of
//! the iterative solver with its multigrid hierarchy (built on the CPU, see
//! [`crate::amg`]), and the matrix-free voxel system of topology
//! optimisation ([`crate::voxel`]). Its [`InnerSolver`] solves `A d = r`
//! approximately in its own precision:
//!
//! - **CPU** (f64): conjugate gradients with the multigrid V-cycle (or the
//!   voxel system's diagonal); it reaches the solver's tolerance itself.
//! - **GPU** (f32, mixed precision): Apple GPUs have no f64 and consumer
//!   GPUs run it slowly, so the device iterates in f32 (conjugate gradients
//!   with a Chebyshev-smoothed V-cycle, or the voxel system's diagonal)
//!   and the CPU keeps the solution and the residuals in f64: an outer
//!   flexible conjugate gradient method (Notay, "Flexible conjugate
//!   gradients", SIAM J. Sci. Comput. 22, 2000), whose preconditioner is
//!   the device's inner solve, runs to the same tolerance as the CPU
//!   backend. It is iterative refinement in f64 (Goeddeke, Strzodka and
//!   Turek, "Performance and accuracy of hardware-oriented native-,
//!   emulated- and mixed-precision solvers in FEM simulations", 2007) with
//!   each correction made A-orthogonal to the last few, which keeps it
//!   converging where f32's rounding limits a single inner solve.
//!
//! **The choice** ([`ComputeChoice`]): the GPU when the caller allows it
//! (the user's preference, [`Control::with_gpu`]), a GPU that computes is
//! there (a hardware one: a software adapter is slower than the CPU
//! backend) and the system has at least [`GPU_MIN_DOFS`] unknowns, where
//! the device's speed outweighs copying the system to it; the CPU
//! otherwise, and for everything else (meshing, assembly, the direct
//! factorisation). A system larger than the device's buffers or memory is
//! solved on the CPU as well (a choice by size, made before solving, as the
//! direct solver is chosen by its memory). A device that fails while
//! solving stops the solve with that reason in words: the message says how
//! to solve on the CPU, the device's own error goes to the log
//! ([`take_gpu_fault`]).

use std::sync::Arc;

use crate::amg::Amg;
use crate::control::Control;
use crate::error::{FeaError, GpuFailure};
use crate::sparse::CsrMatrix;
use crate::voxel::VoxelSystem;

/// The smallest system the automatic choice solves on the GPU (proposed:
/// set from measurements on the reference machines, as the direct solver's
/// memory threshold is).
pub const GPU_MIN_DOFS: usize = 200_000;

/// The relative residual each inner f32 solve aims at (or less, when the
/// outer method needs less to reach its tolerance).
const INNER_TOLERANCE: f64 = 1e-4;

/// The outer iterations before the mixed-precision solve gives up.
const MAX_OUTER: usize = 200;

/// The earlier directions each outer direction is made A-orthogonal to.
const KEPT_DIRECTIONS: usize = 4;

/// The most iterations of one inner f32 solve: one that f32's rounding
/// stalls above its aim hands its correction to the outer method rather
/// than running on.
const INNER_MAX_ITERATIONS: usize = 1000;

/// Where the iterative solvers' work runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComputeChoice {
    /// The GPU when one is there, allowed, and the system large enough to
    /// gain ([`GPU_MIN_DOFS`]); the CPU otherwise.
    #[default]
    Auto,
    /// Always the CPU (the reference).
    Cpu,
    /// The GPU whatever the system's size, a software adapter when the
    /// machine has no hardware one (comparisons and tests); refused when
    /// there is none or the caller does not allow it.
    Gpu,
}

/// The precision a backend computes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// f64: the backend reaches the solver's tolerance itself.
    Double,
    /// f32: the CPU's outer method in f64 drives it.
    Single,
}

/// What an inner solve gives: the correction, the iterations it ran and
/// the relative residual it reached as its own precision measures it.
#[derive(Clone, Debug)]
pub struct InnerSolve {
    /// `d ≈ A⁻¹ r`.
    pub x: Vec<f64>,
    /// Iterations run.
    pub iterations: usize,
    /// `‖r − A d‖ / ‖r‖` as measured by the backend.
    pub residual: f64,
}

/// Approximate solves `A d = r` of one prepared system, from zero.
pub trait InnerSolver: Send + Sync {
    /// Iterates until `‖r − A d‖ ≤ tolerance ‖r‖` or `max_iterations`;
    /// stops with [`FeaError::Cancelled`] soon after the control's flag.
    fn solve(
        &self,
        r: &[f64],
        tolerance: f64,
        max_iterations: usize,
        control: &Control,
    ) -> Result<InnerSolve, FeaError>;

    /// The bytes it holds on its device.
    fn memory(&self) -> u64;
}

/// A compute backend.
pub trait ComputeBackend: Send + Sync {
    /// Its device in words: `CPU`, or the GPU's name.
    fn device(&self) -> String;

    /// The precision it computes in.
    fn precision(&self) -> Precision;

    /// Prepares the inner solves of the sparse system `a` preconditioned
    /// by its multigrid hierarchy `amg`.
    fn sparse(
        &self,
        a: &Arc<CsrMatrix>,
        amg: &Arc<Amg>,
        control: &Control,
    ) -> Result<Box<dyn InnerSolver>, FeaError>;

    /// Prepares the inner solves of a voxel system (topology
    /// optimisation's matrix-free solver), preconditioned by its diagonal.
    fn voxel(
        &self,
        system: &Arc<VoxelSystem>,
        control: &Control,
    ) -> Result<Box<dyn InnerSolver>, FeaError>;
}

/// The CPU backend: f64, the reference of every other.
pub struct CpuBackend;

impl ComputeBackend for CpuBackend {
    fn device(&self) -> String {
        "CPU".to_owned()
    }

    fn precision(&self) -> Precision {
        Precision::Double
    }

    fn sparse(
        &self,
        a: &Arc<CsrMatrix>,
        amg: &Arc<Amg>,
        _control: &Control,
    ) -> Result<Box<dyn InnerSolver>, FeaError> {
        Ok(Box::new(CpuAmgPcg {
            a: Arc::clone(a),
            amg: Arc::clone(amg),
        }))
    }

    fn voxel(
        &self,
        system: &Arc<VoxelSystem>,
        _control: &Control,
    ) -> Result<Box<dyn InnerSolver>, FeaError> {
        Ok(Box::new(crate::voxel::CpuVoxelPcg::new(Arc::clone(system))))
    }
}

/// Conjugate gradients preconditioned by one V-cycle of the multigrid
/// hierarchy, in f64 on the CPU.
struct CpuAmgPcg {
    a: Arc<CsrMatrix>,
    amg: Arc<Amg>,
}

impl InnerSolver for CpuAmgPcg {
    fn solve(
        &self,
        b: &[f64],
        tolerance: f64,
        max_iterations: usize,
        control: &Control,
    ) -> Result<InnerSolve, FeaError> {
        let a = &self.a;
        pcg(
            b,
            tolerance,
            max_iterations,
            control,
            |x, y| a.mul(x, y),
            |r, z| self.amg.apply(r, z),
        )
    }

    fn memory(&self) -> u64 {
        0
    }
}

/// Preconditioned conjugate gradients from zero in f64 (the CPU backend's
/// inner solve): `apply` is `y = A x`, `precondition` `z = M⁻¹ r`.
pub(crate) fn pcg(
    b: &[f64],
    tolerance: f64,
    max_iterations: usize,
    control: &Control,
    apply: impl Fn(&[f64], &mut [f64]),
    precondition: impl Fn(&[f64], &mut [f64]),
) -> Result<InnerSolve, FeaError> {
    let n = b.len();
    let mut x = vec![0.0; n];
    let b_norm = dot(b, b).sqrt();
    if b_norm == 0.0 {
        return Ok(InnerSolve {
            x,
            iterations: 0,
            residual: 0.0,
        });
    }
    let mut r = b.to_vec();
    let mut z = vec![0.0; n];
    precondition(&r, &mut z);
    let mut p = z.clone();
    let mut q = vec![0.0; n];
    let mut rz = dot(&r, &z);
    let mut residual = 1.0;
    let mut iterations = 0;
    for iteration in 1..=max_iterations {
        control.check()?;
        apply(&p, &mut q);
        let pq = dot(&p, &q);
        // A non-positive curvature: the matrix is not positive definite.
        if pq.is_nan() || pq <= 0.0 {
            break;
        }
        let alpha = rz / pq;
        for ((x, r), (p, q)) in x.iter_mut().zip(r.iter_mut()).zip(p.iter().zip(&q)) {
            *x += alpha * p;
            *r -= alpha * q;
        }
        iterations = iteration;
        residual = dot(&r, &r).sqrt() / b_norm;
        if residual <= tolerance {
            break;
        }
        precondition(&r, &mut z);
        let rz_next = dot(&r, &z);
        let beta = rz_next / rz;
        rz = rz_next;
        for (p, z) in p.iter_mut().zip(&z) {
            *p = z + beta * *p;
        }
    }
    Ok(InnerSolve {
        x,
        iterations,
        residual,
    })
}

/// The backend `choice` gives for a system of `dofs` unknowns under
/// `control`'s preference.
pub fn select(
    dofs: usize,
    choice: ComputeChoice,
    control: &Control,
) -> Result<Arc<dyn ComputeBackend>, FeaError> {
    let cpu = || -> Arc<dyn ComputeBackend> { Arc::new(CpuBackend) };
    match choice {
        ComputeChoice::Cpu => Ok(cpu()),
        ComputeChoice::Auto if !control.gpu_allowed() || dofs < GPU_MIN_DOFS => Ok(cpu()),
        ComputeChoice::Auto => Ok(gpu_backend(false).unwrap_or_else(cpu)),
        ComputeChoice::Gpu if !control.gpu_allowed() => Err(FeaError::Gpu(GpuFailure::Unavailable)),
        ComputeChoice::Gpu => gpu_backend(true).ok_or(FeaError::Gpu(GpuFailure::Unavailable)),
    }
}

/// The name of the GPU the backend computes on: the best hardware one, or
/// with `software` also an adapter that emulates one on the CPU; none
/// when there is none (or the crate is built without the GPU backend).
pub fn gpu_device(software: bool) -> Option<String> {
    gpu_backend(software).map(|backend| backend.device())
}

/// Why a GPU that is there could not be opened (its kernels did not
/// compile, its device was refused): none when there is no GPU at all or
/// one opened. Tests tell "no GPU here" from a fault of the backend by it.
pub fn gpu_failure() -> Option<String> {
    #[cfg(feature = "gpu")]
    {
        crate::gpu::failure()
    }
    #[cfg(not(feature = "gpu"))]
    {
        None
    }
}

/// Why a GPU stopped last while solving, in its own words and taken: for
/// the log of a solve that ended with [`GpuFailure::Stopped`]. An
/// airflow's GPU (`core/flow`) keeps its words in the same place.
pub fn take_gpu_fault() -> Option<String> {
    #[cfg(feature = "gpu")]
    {
        mitcad_gpu::take_fault()
    }
    #[cfg(not(feature = "gpu"))]
    {
        None
    }
}

#[cfg(feature = "gpu")]
fn gpu_backend(software: bool) -> Option<Arc<dyn ComputeBackend>> {
    crate::gpu::backend(software)
}

#[cfg(not(feature = "gpu"))]
fn gpu_backend(_software: bool) -> Option<Arc<dyn ComputeBackend>> {
    None
}

/// A system's inner solver on the backend chosen, with its precision and
/// device. The automatic choice takes the CPU when the system does not fit
/// the GPU.
pub(crate) fn prepare<T>(
    dofs: usize,
    choice: ComputeChoice,
    control: &Control,
    build: impl Fn(&dyn ComputeBackend) -> Result<T, FeaError>,
) -> Result<(T, Precision, String), FeaError> {
    let backend = select(dofs, choice, control)?;
    match build(backend.as_ref()) {
        Ok(inner) => Ok((inner, backend.precision(), backend.device())),
        Err(FeaError::Gpu(GpuFailure::TooLarge)) if choice == ComputeChoice::Auto => {
            let cpu = CpuBackend;
            Ok((build(&cpu)?, cpu.precision(), cpu.device()))
        }
        Err(error) => Err(error),
    }
}

/// Solves `A x = b` to the relative residual `tolerance` with an inner
/// solver of the given precision; `apply` is `y = A x` in f64, `start` a
/// first guess (a warm start: the previous solution of a sequence of
/// solves). Also returns the inner iterations.
///
/// An f64 inner solver solves for the correction of the start alone. An
/// f32 one is the preconditioner of the outer flexible conjugate gradient
/// method in f64 (the module's note).
#[allow(clippy::too_many_arguments)]
pub(crate) fn solve(
    apply: &(dyn Fn(&[f64], &mut [f64]) + Sync),
    b: &[f64],
    start: Option<&[f64]>,
    inner: &dyn InnerSolver,
    precision: Precision,
    tolerance: f64,
    max_iterations: usize,
    control: &Control,
) -> Result<(Vec<f64>, usize), FeaError> {
    let n = b.len();
    let b_norm = dot(b, b).sqrt();
    if b_norm == 0.0 {
        return Ok((vec![0.0; n], 0));
    }
    let (mut x, mut r) = match start {
        Some(start) => {
            let mut ax = vec![0.0; n];
            apply(start, &mut ax);
            let r: Vec<f64> = b.iter().zip(&ax).map(|(b, ax)| b - ax).collect();
            (start.to_vec(), r)
        }
        None => (vec![0.0; n], b.to_vec()),
    };
    let mut residual = dot(&r, &r).sqrt() / b_norm;
    if residual <= tolerance {
        return Ok((x, 0));
    }
    if precision == Precision::Double {
        let solved = inner.solve(&r, tolerance / residual, max_iterations, control)?;
        let reached = solved.residual * residual;
        if reached > tolerance {
            return Err(FeaError::NotConverged {
                iterations: solved.iterations,
                residual: reached,
            });
        }
        for (x, d) in x.iter_mut().zip(&solved.x) {
            *x += d;
        }
        return Ok((x, solved.iterations));
    }
    // The outer flexible conjugate gradients in f64: each direction the
    // inner f32 solve's correction, made A-orthogonal to the last ones.
    let mut kept: Vec<(Vec<f64>, Vec<f64>, f64)> = Vec::with_capacity(KEPT_DIRECTIONS);
    let mut total = 0;
    let mut q = vec![0.0; n];
    for _outer in 0..MAX_OUTER {
        control.check()?;
        if total >= max_iterations {
            break;
        }
        let wanted = (0.5 * tolerance / residual).clamp(INNER_TOLERANCE, 0.5);
        let solved = inner.solve(
            &r,
            wanted,
            (max_iterations - total).min(INNER_MAX_ITERATIONS),
            control,
        )?;
        total += solved.iterations;
        let mut p = solved.x;
        if p.iter().any(|v| !v.is_finite()) || p.iter().all(|v| *v == 0.0) {
            break;
        }
        apply(&p, &mut q);
        for (pj, qj, pqj) in &kept {
            let along = dot(&p, qj) / pqj;
            for ((p, q), (pj, qj)) in p.iter_mut().zip(q.iter_mut()).zip(pj.iter().zip(qj)) {
                *p -= along * pj;
                *q -= along * qj;
            }
        }
        let pq = dot(&p, &q);
        if pq.is_nan() || pq <= 0.0 {
            break;
        }
        let alpha = dot(&p, &r) / pq;
        for ((x, r), (p, q)) in x.iter_mut().zip(r.iter_mut()).zip(p.iter().zip(&q)) {
            *x += alpha * p;
            *r -= alpha * q;
        }
        residual = dot(&r, &r).sqrt() / b_norm;
        // The recurrence's residual in f64, as the CPU backend's conjugate
        // gradients measure theirs (`q = A p` exact in f64 either way).
        if residual <= tolerance {
            return Ok((x, total));
        }
        if kept.len() == KEPT_DIRECTIONS {
            kept.remove(0);
        }
        kept.push((p, q.clone(), pq));
    }
    Err(FeaError::NotConverged {
        iterations: total,
        residual,
    })
}

/// `y = A x` on the machine's cores (the outer method's products of the
/// mixed-precision solve): the rows in one slice per thread.
pub(crate) fn mul_parallel(a: &CsrMatrix, x: &[f64], y: &mut [f64]) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = a.n.div_ceil(threads).max(4096);
    if a.n <= chunk {
        a.mul(x, y);
        return;
    }
    std::thread::scope(|scope| {
        for (index, rows) in y.chunks_mut(chunk).enumerate() {
            let first = index * chunk;
            scope.spawn(move || {
                for (offset, out) in rows.iter_mut().enumerate() {
                    let row = first + offset;
                    let range = a.row_start[row]..a.row_start[row + 1];
                    *out = a.cols[range.clone()]
                        .iter()
                        .zip(&a.vals[range])
                        .map(|(col, value)| value * x[*col])
                        .sum();
                }
            });
        }
    });
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
