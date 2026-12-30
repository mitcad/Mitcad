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
//! solved on the CPU as well, once (a choice by size, made while the system
//! is copied and before solving, as the direct solver is chosen by its
//! memory), and so is one whose copy on a GPU that uses the computer's own
//! memory would not fit beside the CPU's in the memory the solve may use
//! (mitcad#7364); the solution then names the GPU that was too small
//! ([`crate::StaticSolution::gpu_full`], mitcad#7295), and where the CPU has no room either
//! the solve is refused ([`GpuFailure::NeitherFits`]). A device that fails while
//! solving stops the solve with that reason in words: the message says how
//! to solve on the CPU, the device's own error goes to the log
//! ([`take_gpu_fault`]).

use std::sync::Arc;

use crate::amg::Amg;
use crate::control::{CancelFlag, Control};
use crate::error::{FeaError, GpuFailure};
use crate::parallel;
use crate::system_note::SystemNote;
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
    /// Whether it stopped because it was as exact as asked.
    pub reached: bool,
}

/// The share of a solution that may be left, both of the residual and of the
/// solution in the energy norm `√(dᵀ A d)`; zero: the residual's own tolerance
/// alone counts (mitcad#7338).
///
/// The residual alone does not tell a rough solution from a poor one: where a
/// body gives way easily a small force left is a large part of the solution.
/// Conjugate gradients tell the energy as they go: the step `k` adds
/// `α_k r_kᵀ z_k` to `dᵀ A d`, so the last few steps' sum is about what was
/// left before them (Hestenes and Stiefel, 1952; Strakoš and Tichý, "On error
/// estimation in the conjugate gradient method and why it works in finite
/// precision computations", ETNA 13, 2002).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rough(pub f64);

/// The last steps of conjugate gradients whose energy tells what is left.
const LAST_STEPS: usize = 10;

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

    /// [`Self::solve`] that may also stop at a rough solution ([`Rough`],
    /// mitcad#7338), where the backend can tell one.
    fn solve_roughly(
        &self,
        r: &[f64],
        tolerance: f64,
        _rough: Rough,
        max_iterations: usize,
        control: &Control,
    ) -> Result<InnerSolve, FeaError> {
        self.solve(r, tolerance, max_iterations, control)
    }

    /// The bytes it holds on its device.
    fn memory(&self) -> u64;
}

/// A compute backend.
pub trait ComputeBackend: Send + Sync {
    /// Its device in words: `CPU`, or the GPU's name.
    fn device(&self) -> String;

    /// The precision it computes in.
    fn precision(&self) -> Precision;

    /// Whether what it copies of a system lies in the computer's own memory,
    /// beside the CPU's (a GPU without memory of its own, mitcad#7364).
    fn shares_memory(&self) -> bool {
        false
    }

    /// Prepares the inner solves of the sparse system whose multigrid
    /// hierarchy is `amg`, preconditioned by it.
    fn sparse(&self, amg: &Arc<Amg>, control: &Control) -> Result<Box<dyn InnerSolver>, FeaError>;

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

    fn sparse(&self, amg: &Arc<Amg>, _control: &Control) -> Result<Box<dyn InnerSolver>, FeaError> {
        amg.prepare_smoothers()?;
        Ok(Box::new(CpuAmgPcg {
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
        self.solve_roughly(b, tolerance, Rough::default(), max_iterations, control)
    }

    fn solve_roughly(
        &self,
        b: &[f64],
        tolerance: f64,
        rough: Rough,
        max_iterations: usize,
        control: &Control,
    ) -> Result<InnerSolve, FeaError> {
        let a = self.amg.matrix();
        let stop = control.cancel_flag();
        // One pool for all the iterations (mitcad#7015).
        parallel::in_pool(a.nnz(), || {
            pcg(
                b,
                tolerance,
                rough,
                max_iterations,
                stop,
                |x, y| a.mul(x, y),
                |r, z| self.amg.apply(r, z),
            )
        })
    }

    fn memory(&self) -> u64 {
        0
    }
}

/// Preconditioned conjugate gradients from zero in f64 (the CPU backend's
/// inner solve): `apply` is `y = A x`, `precondition` `z = M⁻¹ r`; every
/// iteration checks `stop`. They end at the relative residual `tolerance`, or
/// before it at a solution as `rough` as asked.
pub(crate) fn pcg(
    b: &[f64],
    tolerance: f64,
    rough: Rough,
    max_iterations: usize,
    stop: CancelFlag<'_>,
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
            reached: true,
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
    let mut reached = false;
    // The energy of the solution so far, and what each of the last steps
    // added to it.
    let mut energy = 0.0;
    let mut last = [0.0; LAST_STEPS];
    let share = rough.0 * rough.0;
    for iteration in 1..=max_iterations {
        stop.check()?;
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
        energy += alpha * rz;
        last[iteration % LAST_STEPS] = alpha * rz;
        residual = dot(&r, &r).sqrt() / b_norm;
        let enough = iteration > LAST_STEPS
            && residual <= rough.0
            && last.iter().sum::<f64>() <= share * energy;
        if residual <= tolerance || enough {
            reached = true;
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
        reached,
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
        ComputeChoice::Auto if !control.gpu_allowed() => Ok(cpu()),
        // A test's choice of the GPU for a small system (mitcad#7295).
        ComputeChoice::Auto if any_adapter() => {
            Ok(gpu_backend_until(true, control)?.unwrap_or_else(cpu))
        }
        ComputeChoice::Auto if dofs < GPU_MIN_DOFS => Ok(cpu()),
        ComputeChoice::Auto => Ok(gpu_backend_until(false, control)?.unwrap_or_else(cpu)),
        ComputeChoice::Gpu if !control.gpu_allowed() => Err(FeaError::Gpu(GpuFailure::Unavailable)),
        ComputeChoice::Gpu => {
            gpu_backend_until(true, control)?.ok_or(FeaError::Gpu(GpuFailure::Unavailable))
        }
    }
}

/// How often the wait for the GPU's first open looks at the cancel.
const OPEN_LOOK: std::time::Duration = std::time::Duration::from_millis(50);

/// The GPU backend, opened on a thread of its own while `control`'s cancel
/// is looked at (mitcad#6426): the first open (wgpu's adapter and device
/// and the kernels' compile, which wgpu does without a way to stop it) may
/// take seconds. A cancel ends the wait; the open goes on to its end, and
/// the next solve takes the device it opened.
fn gpu_backend_until(
    software: bool,
    control: &Control,
) -> Result<Option<Arc<dyn ComputeBackend>>, FeaError> {
    control.check()?;
    if open_fault() {
        return Ok(None);
    }
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // The receiver may have stopped waiting: nothing to tell then.
        let _ = send.send(gpu_backend(software));
    });
    loop {
        match receive.recv_timeout(OPEN_LOOK) {
            Ok(backend) => {
                control.check()?;
                return Ok(backend);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => control.check()?,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
        }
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

/// Why a GPU stopped last while solving, or that its memory was full, in
/// its own words and taken: for the log of a solve that ended with
/// [`GpuFailure::Stopped`] or on the CPU in the GPU's place. An airflow's
/// GPU (`core/flow`) keeps its words in the same place.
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

/// The bytes that decide whether a GPU without memory of its own can take a
/// system (mitcad#7364).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Footprint {
    /// What the CPU holds of the system.
    pub(crate) held: u64,
    /// What the GPU's copy of it takes.
    pub(crate) copied: u64,
    /// What the solve may use of the computer's memory.
    pub(crate) allowed: u64,
}

impl Footprint {
    /// Whether `backend`'s copy fits beside what the CPU holds.
    fn fits(&self, backend: &dyn ComputeBackend) -> bool {
        !backend.shares_memory() || self.held.saturating_add(self.copied) <= self.allowed
    }
}

/// Whether a test lets the automatic choice take any adapter for a system
/// of any size.
fn any_adapter() -> bool {
    #[cfg(feature = "gpu")]
    {
        mitcad_gpu::testing::any_adapter()
    }
    #[cfg(not(feature = "gpu"))]
    {
        false
    }
}

/// Whether a test planned the CPU's memory to be full too.
fn cpu_fault() -> bool {
    #[cfg(feature = "gpu")]
    {
        mitcad_gpu::testing::fault_at(mitcad_gpu::testing::CPU).is_some()
    }
    #[cfg(not(feature = "gpu"))]
    {
        false
    }
}

/// Whether a test planned that no GPU opens for this solve.
fn open_fault() -> bool {
    #[cfg(feature = "gpu")]
    {
        mitcad_gpu::testing::fault_at(mitcad_gpu::testing::OPEN).is_some()
    }
    #[cfg(not(feature = "gpu"))]
    {
        false
    }
}

/// The vectors of a system's unknowns that conjugate gradients on the CPU
/// and the solve around them hold at once: the solution and residual of
/// each, the direction, its product and the preconditioned residual, and
/// one to spare.
const CPU_VECTORS: usize = 8;

/// Refuses a system whose vectors the computer has no memory for. A solve
/// that went to the CPU because the GPU was full asks first: an allocation
/// that fails later ends the program.
fn room_on_cpu(dofs: usize) -> Result<(), FeaError> {
    let mut vectors: Vec<f64> = Vec::new();
    let refused = vectors
        .try_reserve_exact(dofs.saturating_mul(CPU_VECTORS))
        .is_err();
    if refused || cpu_fault() {
        return Err(FeaError::Gpu(GpuFailure::NeitherFits));
    }
    Ok(())
}

/// What a system is solved with ([`prepare`]).
pub(crate) struct Chosen<T> {
    /// What the backend prepared.
    pub inner: T,
    /// The backend's precision.
    pub precision: Precision,
    /// The backend's device.
    pub device: String,
    /// The GPU whose memory did not hold the system, so that the CPU solves
    /// it in its place.
    pub gpu_full: Option<String>,
}

/// A system's inner solver on the backend chosen, with its precision and
/// device. The automatic choice takes the CPU when the system does not fit
/// the GPU, or the computer's memory with the copy of a GPU that uses it too.
pub(crate) fn prepare<T>(
    dofs: usize,
    choice: ComputeChoice,
    footprint: Footprint,
    control: &Control,
    build: impl Fn(&dyn ComputeBackend) -> Result<T, FeaError>,
) -> Result<Chosen<T>, FeaError> {
    let backend = select(dofs, choice, control)?;
    prepare_on(backend, dofs, choice, footprint, control, build)
}

/// [`prepare`] on the backend selected.
fn prepare_on<T>(
    backend: Arc<dyn ComputeBackend>,
    dofs: usize,
    choice: ComputeChoice,
    footprint: Footprint,
    control: &Control,
    build: impl Fn(&dyn ComputeBackend) -> Result<T, FeaError>,
) -> Result<Chosen<T>, FeaError> {
    // Told before anything is copied: a copy that ends the program would
    // leave no trace of where it was made.
    let told = |backend: &dyn ComputeBackend| {
        control.note(SystemNote::Device {
            name: backend.device(),
            held: footprint.held,
            copied: match backend.precision() {
                Precision::Double => 0,
                Precision::Single => footprint.copied,
            },
            shared: backend.shares_memory(),
        });
    };
    let built = if footprint.fits(backend.as_ref()) {
        told(backend.as_ref());
        build(backend.as_ref())
    } else {
        Err(FeaError::Gpu(GpuFailure::TooLarge))
    };
    match built {
        Ok(inner) => Ok(Chosen {
            inner,
            precision: backend.precision(),
            device: backend.device(),
            gpu_full: None,
        }),
        Err(FeaError::Gpu(GpuFailure::TooLarge)) if choice == ComputeChoice::Auto => {
            let gpu = backend.device();
            // A device lost with its memory is held by nobody now.
            drop(backend);
            #[cfg(feature = "gpu")]
            crate::gpu::forget_stopped();
            control.check()?;
            room_on_cpu(dofs)?;
            let cpu = CpuBackend;
            told(&cpu);
            Ok(Chosen {
                inner: build(&cpu)?,
                precision: cpu.precision(),
                device: cpu.device(),
                gpu_full: Some(gpu),
            })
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

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A GPU that is not there: a system goes no further than its copy.
    struct Emulated {
        shares_memory: bool,
    }

    impl ComputeBackend for Emulated {
        fn device(&self) -> String {
            "GPU".to_owned()
        }

        fn precision(&self) -> Precision {
            Precision::Single
        }

        fn shares_memory(&self) -> bool {
            self.shares_memory
        }

        fn sparse(&self, _: &Arc<Amg>, _: &Control) -> Result<Box<dyn InnerSolver>, FeaError> {
            unreachable!("only its choice is asked for")
        }

        fn voxel(
            &self,
            _: &Arc<VoxelSystem>,
            _: &Control,
        ) -> Result<Box<dyn InnerSolver>, FeaError> {
            unreachable!("only its choice is asked for")
        }
    }

    /// mitcad#7364: an integrated GPU's copy of a system lies in the
    /// computer's memory too. A system whose copy does not fit there beside
    /// the CPU's is not copied; a GPU with memory of its own takes it.
    #[test]
    fn a_gpu_in_the_computers_memory_takes_what_fits_beside_the_cpus() {
        let chosen = |shares_memory, copied, choice| {
            let copies = RefCell::new(Vec::new());
            let footprint = Footprint {
                held: 700,
                copied,
                allowed: 1000,
            };
            let made = prepare_on(
                Arc::new(Emulated { shares_memory }),
                3,
                choice,
                footprint,
                &Control::none(),
                |backend| {
                    copies.borrow_mut().push(backend.device());
                    Ok(())
                },
            );
            let device = made.map(|made| (made.device, made.gpu_full));
            (device, copies.into_inner())
        };
        let auto = ComputeChoice::Auto;
        let on = |device: &str, full: Option<&str>| {
            let solved = (device.to_owned(), full.map(str::to_owned));
            (Ok(solved), vec![device.to_owned()])
        };
        assert_eq!(chosen(true, 300, auto), on("GPU", None));
        // The solution names the GPU, as for one whose own memory is full.
        assert_eq!(chosen(true, 301, auto), on("CPU", Some("GPU")));
        assert_eq!(chosen(false, 301, auto), on("GPU", None));
        // Asked for, it is refused in words, and nothing is copied.
        assert_eq!(
            chosen(true, 301, ComputeChoice::Gpu),
            (Err(FeaError::Gpu(GpuFailure::TooLarge)), Vec::new())
        );
    }

    /// Stiffnesses from 1 to 1000 without a preconditioner: a rough solution
    /// takes fewer iterations, and no more of it is left than asked, of the
    /// residual and in the energy norm.
    #[test]
    fn a_rough_solution_leaves_no_more_than_asked() {
        let n = 400;
        let stiffness: Vec<f64> = (0..n)
            .map(|k| 1000f64.powf(k as f64 / (n - 1) as f64))
            .collect();
        let b = vec![1.0; n];
        let solve = |rough: Rough| {
            pcg(
                &b,
                1e-7,
                rough,
                1000,
                Control::none().cancel_flag(),
                |x, y| {
                    for ((y, x), k) in y.iter_mut().zip(x).zip(&stiffness) {
                        *y = k * x;
                    }
                },
                |r, z| z.copy_from_slice(r),
            )
            .expect("solves")
        };
        let exact = solve(Rough::default());
        assert!(exact.reached && exact.residual <= 1e-7);
        for share in [0.1, 0.01] {
            let rough = solve(Rough(share));
            assert!(rough.reached && rough.residual <= share);
            assert!(rough.iterations < exact.iterations);
            let energy = |x: &dyn Fn(usize) -> f64| -> f64 {
                (0..n).map(|k| stiffness[k] * x(k).powi(2)).sum()
            };
            let left = energy(&|k| rough.x[k] - 1.0 / stiffness[k]);
            let whole = energy(&|k| 1.0 / stiffness[k]);
            let left = (left / whole).sqrt();
            assert!(left <= share, "{left} left of {share}");
        }
    }
}
