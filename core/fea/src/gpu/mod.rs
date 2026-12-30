// SPDX-License-Identifier: MIT
//! The GPU backend (mitcad#3282): wgpu's compute shaders (WGSL) over
//! Vulkan, Metal and DX12, in f32 (the module `compute` says how its
//! inner solves fit into the CPU's outer method in f64).
//!
//! - **The device:** the best adapter that computes, opened once per run
//!   and shared: a discrete GPU before an integrated one; a software
//!   adapter (an emulation on the CPU, such as Mesa's lavapipe) only when
//!   the caller asks for any GPU. Its limits are the adapter's own (large
//!   buffers); a system larger than its buffers or memory is refused as
//!   too large while it is copied, and the automatic choice then solves it
//!   on the CPU (mitcad#7295). A GPU that uses the computer's own memory
//!   takes a system only when its copy fits beside the CPU's in the memory
//!   the solve may use (mitcad#7364). A device that stopped is opened again
//!   for the next solve.
//! - **The sparse system:** the matrix and the whole multigrid hierarchy
//!   in compressed rows (f32 values, u32 indices); the product runs 32
//!   invocations per row. The V-cycle smooths with Chebyshev polynomials
//!   of `D⁻¹ A` of degree 2 before and after the coarse correction (Adams,
//!   Brezina, Hu and Tuminaro, "Parallel multigrid smoothing: polynomial
//!   versus Gauss–Seidel", J. Comput. Phys. 188, 2003), over `[0.1 ρ, 1.1
//!   ρ]` with ρ the hierarchy's bound on the spectral radius: the same
//!   polynomial before and after keeps the cycle symmetric, as conjugate
//!   gradients need, and every row is smoothed at once (Gauss–Seidel's
//!   sweeps run row after row). The coarsest level is solved with its
//!   dense factor in one workgroup, or by Chebyshev steps when the
//!   hierarchy has none.
//! - **The voxel system:** the element matrix, the voxels' factors and the
//!   held components; the matrix-free product node by node as on the CPU,
//!   preconditioned by the diagonal.
//! - **Conjugate gradients** stay on the device: the dot products reduce
//!   in two kernels and a one-invocation step updates α and β in a small
//!   buffer the next kernels read, so the CPU only reads that buffer after
//!   each batch of iterations to see the residual, the iterations and
//!   whether the method broke down. A batch is sized to take about a
//!   tenth of a second, so a cancel stops the solve within a second. The
//!   first is one iteration, whatever the device: on a slow one several
//!   V-cycles together could reach the time after which the driver stops
//!   the device (2 s on Windows).
//! - **Failures:** a validation or memory error while copying the system
//!   is caught in an error scope (memory: too large); one while solving,
//!   or a lost device, stops the solve with [`GpuFailure::Stopped`], which
//!   carries the device's own error.

mod shaders;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mitcad_gpu::{Batch, Device, Failure, Kept, bytemuck, wgpu};

use self::shaders::Kernel;
use crate::amg::{Amg, COARSEST_SWEEPS, Coarsest, Rect};
use crate::compute::{ComputeBackend, InnerSolve, InnerSolver, Precision};
use crate::control::Control;
use crate::error::{FeaError, GpuFailure};
use crate::voxel::VoxelSystem;

/// Invocations per workgroup (every kernel's).
const GROUP: usize = 256;
/// The most workgroups of a dot product's partial sums.
const DOT_GROUPS: usize = 1024;
/// The most rows of the coarsest level's dense solve (its workgroup
/// array).
const DENSE_MAX: usize = 3072;
/// The Chebyshev smoother's degree before and after the coarse correction.
const CHEBYSHEV_DEGREE: usize = 2;
/// The Chebyshev smoother's interval, as shares of ρ.
const CHEBYSHEV_LOW: f64 = 0.1;
const CHEBYSHEV_HIGH: f64 = 1.1;
/// A batch of iterations aims at this long on the device.
const BATCH_TIME: Duration = Duration::from_millis(100);
/// The iterations of a solve's first batch, before its time is known.
const FIRST_BATCH: usize = 1;
/// The most iterations in one batch.
const MAX_BATCH: usize = 512;
/// The scalars conjugate gradients keep on the device (`shaders::SCALAR`).
const SCALARS: usize = 8;

fn too_large() -> FeaError {
    FeaError::Gpu(GpuFailure::TooLarge)
}

impl From<Failure> for FeaError {
    fn from(failure: Failure) -> Self {
        FeaError::Gpu(match failure {
            Failure::TooLarge => GpuFailure::TooLarge,
            Failure::Stopped(why) => GpuFailure::Stopped(why),
        })
    }
}

/// An opened GPU with the kernels' pipelines.
pub(crate) struct Gpu {
    base: Device,
    pipelines: Vec<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
}

impl std::ops::Deref for Gpu {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.base
    }
}

static HARDWARE: Kept<Gpu> = Kept::new();
static SOFTWARE: Kept<Gpu> = Kept::new();
static FAILURE: Mutex<Option<String>> = Mutex::new(None);

/// The GPU backend on the best hardware GPU, or with `software` on any
/// adapter that computes; none when there is none.
pub(crate) fn backend(software: bool) -> Option<Arc<dyn ComputeBackend>> {
    let usable = |gpu: &Gpu| gpu.usable();
    let gpu = match HARDWARE.get(usable, || open(false)) {
        Some(gpu) => gpu,
        None if software => SOFTWARE.get(usable, || open(true))?,
        None => return None,
    };
    Some(Arc::new(GpuBackend { gpu }))
}

/// Lets go of a device that stopped, so that its memory is given back
/// before a solve that goes on without it (mitcad#7295).
pub(crate) fn forget_stopped() {
    for kept in [&HARDWARE, &SOFTWARE] {
        kept.forget_stopped(|gpu| gpu.usable());
    }
}

/// Why an adapter that was there could not be opened (its kernels did not
/// compile, its device was refused); none when there was no adapter at
/// all or one opened.
pub(crate) fn failure() -> Option<String> {
    FAILURE.lock().ok().and_then(|failure| failure.clone())
}

/// Opens the best adapter that computes with what the kernels need, the
/// kernels compiled (`mitcad-gpu`, mitcad#6076).
fn open(software: bool) -> Option<Gpu> {
    let suits = |limits: &wgpu::Limits| {
        limits.max_compute_invocations_per_workgroup >= GROUP as u32
            && limits.max_compute_workgroup_size_x >= GROUP as u32
            && limits.max_compute_workgroup_storage_size >= (DENSE_MAX * 4) as u32
            && limits.max_storage_buffers_per_shader_stage >= 6
    };
    let kernels = |device: &Device| {
        let sources: Vec<(&str, String)> = Kernel::ALL
            .iter()
            .map(|kernel| (kernel.label(), kernel.source()))
            .collect();
        device.kernels(&sources)
    };
    match mitcad_gpu::open("fea", software, suits, kernels) {
        Ok((base, pipelines)) => Some(Gpu { base, pipelines }),
        Err(None) => None,
        Err(Some(reason)) => {
            if let Ok(mut failure) = FAILURE.lock() {
                *failure = Some(reason);
            }
            None
        }
    }
}

/// One kernel's dispatch: its bind group and workgroups.
struct Step {
    kernel: Kernel,
    bind: wgpu::BindGroup,
    groups: [u32; 2],
}

/// A kernel's uniform: sizes, a mode and four coefficients.
fn params(n: usize, m: usize, k: usize, mode: u32, c: [f64; 4]) -> [u32; 8] {
    [
        n as u32,
        m as u32,
        k as u32,
        mode,
        (c[0] as f32).to_bits(),
        (c[1] as f32).to_bits(),
        (c[2] as f32).to_bits(),
        (c[3] as f32).to_bits(),
    ]
}

impl Gpu {
    /// Records steps into a compute pass.
    fn record(&self, pass: &mut wgpu::ComputePass<'_>, steps: &[Step]) {
        for step in steps {
            pass.set_pipeline(&self.pipelines[step.kernel as usize].0);
            pass.set_bind_group(0, &step.bind, &[]);
            pass.dispatch_workgroups(step.groups[0], step.groups[1], 1);
        }
    }
}

/// Makes a system's buffers and steps, counting their bytes and refusing
/// a buffer the device cannot bind.
struct Uploads<'g> {
    gpu: &'g Gpu,
    bytes: u64,
}

impl<'g> Uploads<'g> {
    fn new(gpu: &'g Gpu) -> Self {
        Self { gpu, bytes: 0 }
    }

    fn fits(&mut self, bytes: u64) -> Result<(), FeaError> {
        if !self.gpu.binds(bytes) {
            return Err(too_large());
        }
        self.bytes += bytes;
        Ok(())
    }

    fn usage() -> wgpu::BufferUsages {
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC
    }

    /// A buffer of the values (at least four, so that no binding is
    /// empty).
    fn words(&mut self, label: &str, mut words: Vec<u32>) -> Result<wgpu::Buffer, FeaError> {
        if words.len() < 4 {
            words.resize(4, 0);
        }
        self.fits(4 * words.len() as u64)?;
        let contents = bytemuck::cast_slice(words.as_slice());
        Ok(self.gpu.filled(label, contents, Self::usage())?)
    }

    fn floats(
        &mut self,
        label: &str,
        values: impl Iterator<Item = f64>,
    ) -> Result<wgpu::Buffer, FeaError> {
        self.words(label, values.map(|v| (v as f32).to_bits()).collect())
    }

    fn indices(
        &mut self,
        label: &str,
        values: impl Iterator<Item = usize>,
    ) -> Result<wgpu::Buffer, FeaError> {
        let mut words = Vec::new();
        for value in values {
            words.push(u32::try_from(value).map_err(|_| too_large())?);
        }
        self.words(label, words)
    }

    fn zeros(&mut self, label: &str, len: usize) -> Result<wgpu::Buffer, FeaError> {
        let size = 4 * len.max(4) as u64;
        self.fits(size)?;
        Ok(self.gpu.buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: Self::usage(),
            mapped_at_creation: false,
        })?)
    }

    fn staging(&mut self, label: &str, len: usize) -> Result<wgpu::Buffer, FeaError> {
        Ok(self.gpu.buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: 4 * len.max(4) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })?)
    }

    fn uniform(&self, params: [u32; 8]) -> Result<wgpu::Buffer, FeaError> {
        Ok(self.gpu.filled(
            "fea_params",
            bytemuck::cast_slice(&params),
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        )?)
    }

    /// A step of `kernel` with its uniform (binding 0) and buffers
    /// (bindings 1, 2, …).
    fn step_with(
        &self,
        kernel: Kernel,
        uniform: &wgpu::Buffer,
        buffers: &[&wgpu::Buffer],
        groups: [u32; 2],
    ) -> Step {
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }];
        for (index, buffer) in buffers.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: index as u32 + 1,
                resource: buffer.as_entire_binding(),
            });
        }
        let bind = self
            .gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(kernel.label()),
                layout: &self.gpu.pipelines[kernel as usize].1,
                entries: &entries,
            });
        Step {
            kernel,
            bind,
            groups,
        }
    }

    fn step(
        &self,
        kernel: Kernel,
        params: [u32; 8],
        buffers: &[&wgpu::Buffer],
        groups: [u32; 2],
    ) -> Result<Step, FeaError> {
        let uniform = self.uniform(params)?;
        Ok(self.step_with(kernel, &uniform, buffers, groups))
    }

    /// `y = c` over `n` values.
    fn fill(&self, y: &wgpu::Buffer, n: usize, value: f64) -> Result<Step, FeaError> {
        self.step(
            Kernel::Fill,
            params(n, 0, 0, 0, [value, 0.0, 0.0, 0.0]),
            &[y],
            self.gpu.groups(n.div_ceil(GROUP)),
        )
    }

    /// A sparse product: `y = A x` (mode 0), `y += A x` (1), `y = b − A x`
    /// (2).
    fn spmv(
        &self,
        a: &Matrix,
        mode: u32,
        x: &wgpu::Buffer,
        b: &wgpu::Buffer,
        y: &wgpu::Buffer,
    ) -> Result<Step, FeaError> {
        self.step(
            Kernel::Spmv,
            params(a.rows, 0, 0, mode, [0.0; 4]),
            &[&a.start, &a.cols, &a.vals, x, b, y],
            self.gpu.groups(a.rows.div_ceil(8)),
        )
    }

    /// A matrix in compressed rows.
    fn matrix(
        &mut self,
        rows: usize,
        start: &[usize],
        index: &[u32],
        value: &[f64],
    ) -> Result<Matrix, FeaError> {
        Ok(Matrix {
            rows,
            start: self.indices("fea_rows", start.iter().copied())?,
            cols: self.indices("fea_columns", index.iter().map(|&col| col as usize))?,
            vals: self.floats("fea_values", value.iter().copied())?,
        })
    }

    fn rect(&mut self, a: &Rect) -> Result<Matrix, FeaError> {
        self.matrix(a.rows, &a.start, &a.index, &a.value)
    }
}

/// A sparse matrix on the device.
struct Matrix {
    rows: usize,
    start: wgpu::Buffer,
    cols: wgpu::Buffer,
    vals: wgpu::Buffer,
}

/// Conjugate gradients on the device: its vectors, the steps of its start
/// and of one iteration, and the buffers the CPU reads.
struct Cg {
    n: usize,
    r: wgpu::Buffer,
    x: wgpu::Buffer,
    scalars: wgpu::Buffer,
    read_scalars: wgpu::Buffer,
    read_x: wgpu::Buffer,
    /// The uniforms whose c0 is the squared residual to reach.
    targets: Vec<wgpu::Buffer>,
    start: Vec<Step>,
    iteration: Vec<Step>,
}

/// What makes the steps of an operator or preconditioner from its input and
/// output vectors.
type Steps<'f> =
    dyn Fn(&mut Uploads<'_>, &wgpu::Buffer, &wgpu::Buffer) -> Result<Vec<Step>, FeaError> + 'f;

/// Builds conjugate gradients of `n` unknowns around the operator's steps
/// (`q = A p` from `(p, q)`) and the preconditioner's (`z = M⁻¹ r` from
/// `(r, z)`).
fn build_cg(
    up: &mut Uploads<'_>,
    n: usize,
    operator: &Steps<'_>,
    precondition: &Steps<'_>,
) -> Result<Cg, FeaError> {
    if u32::try_from(n).is_err() {
        return Err(too_large());
    }
    let r = up.zeros("fea_r", n)?;
    let z = up.zeros("fea_z", n)?;
    let p = up.zeros("fea_p", n)?;
    let q = up.zeros("fea_q", n)?;
    let x = up.zeros("fea_x", n)?;
    let scalars = up.zeros("fea_scalars", SCALARS)?;
    let partials = up.zeros("fea_partials", DOT_GROUPS)?;
    let read_scalars = up.staging("fea_read_scalars", SCALARS)?;
    let read_x = up.staging("fea_read_x", n)?;
    let dot_groups = n.div_ceil(GROUP).clamp(1, DOT_GROUPS);
    let elementwise = up.gpu.groups(n.div_ceil(GROUP));
    let mut targets = Vec::new();
    // A dot product into the scalars by `mode`.
    let mut dot = |up: &Uploads<'_>,
                   a: &wgpu::Buffer,
                   b: &wgpu::Buffer,
                   mode: u32|
     -> Result<[Step; 2], FeaError> {
        let partial = up.step(
            Kernel::Dot,
            params(n, 0, 0, 0, [0.0; 4]),
            &[a, b, &partials],
            [dot_groups as u32, 1],
        )?;
        let uniform = up.uniform(params(0, dot_groups, 0, mode, [0.0; 4]))?;
        let scalar = up.step_with(Kernel::Scalar, &uniform, &[&partials, &scalars], [1, 1]);
        if mode == 2 || mode == 4 {
            targets.push(uniform);
        }
        Ok([partial, scalar])
    };
    let mut start = vec![up.fill(&x, n, 0.0)?];
    start.extend(precondition(up, &r, &z)?);
    start.extend(dot(up, &r, &z, 0)?);
    start.push(up.step(
        Kernel::CgP,
        params(n, 0, 0, 1, [0.0; 4]),
        &[&scalars, &z, &p],
        elementwise,
    )?);
    start.extend(dot(up, &r, &r, 4)?);
    let mut iteration = operator(up, &p, &q)?;
    iteration.extend(dot(up, &p, &q, 1)?);
    iteration.push(up.step(
        Kernel::CgXr,
        params(n, 0, 0, 0, [0.0; 4]),
        &[&scalars, &p, &q, &x, &r],
        elementwise,
    )?);
    iteration.extend(dot(up, &r, &r, 2)?);
    iteration.extend(precondition(up, &r, &z)?);
    iteration.extend(dot(up, &r, &z, 3)?);
    iteration.push(up.step(
        Kernel::CgP,
        params(n, 0, 0, 0, [0.0; 4]),
        &[&scalars, &z, &p],
        elementwise,
    )?);
    Ok(Cg {
        n,
        r,
        x,
        scalars,
        read_scalars,
        read_x,
        targets,
        start,
        iteration,
    })
}

impl Cg {
    /// Solves `A d = r` from zero to `tolerance` (relative, as f32
    /// measures it) or `max_iterations`, in batches between which the
    /// control's cancel flag is read.
    fn solve(
        &self,
        gpu: &Gpu,
        r: &[f64],
        tolerance: f64,
        max_iterations: usize,
        control: &Control,
    ) -> Result<InnerSolve, FeaError> {
        let n = self.n;
        // Scaled to a largest entry of 1, which keeps f32's squares in range.
        let scale = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if scale == 0.0 || !scale.is_finite() || max_iterations == 0 {
            return Ok(InnerSolve {
                x: vec![0.0; n],
                iterations: 0,
                residual: 1.0,
                reached: false,
            });
        }
        let scaled: Vec<f32> = r.iter().map(|v| (v / scale) as f32).collect();
        let rr0: f64 = scaled.iter().map(|v| f64::from(*v) * f64::from(*v)).sum();
        let target = ((tolerance * tolerance * rr0) as f32).to_bits();
        gpu.queue
            .write_buffer(&self.r, 0, bytemuck::cast_slice(scaled.as_slice()));
        for uniform in &self.targets {
            gpu.queue
                .write_buffer(uniform, 16, bytemuck::cast_slice(&[target]));
        }
        let mut submitted = 0;
        let mut batch = Batch::new(FIRST_BATCH, MAX_BATCH, BATCH_TIME);
        let mut first = true;
        let state = loop {
            control.check()?;
            let count = batch.size().min(max_iterations - submitted);
            let started = Instant::now();
            gpu.submit("fea_cg", |encoder| {
                {
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("fea_cg"),
                        timestamp_writes: None,
                    });
                    if first {
                        gpu.record(&mut pass, &self.start);
                    }
                    for _ in 0..count {
                        gpu.record(&mut pass, &self.iteration);
                    }
                }
                encoder.copy_buffer_to_buffer(
                    &self.scalars,
                    0,
                    &self.read_scalars,
                    0,
                    (4 * SCALARS) as u64,
                );
            })?;
            let state = gpu.read(&self.read_scalars, (4 * SCALARS) as u64)?;
            first = false;
            submitted += count;
            let (broken, converged) = (state[5] > 0.5, state[6] > 0.5);
            if broken || converged || submitted >= max_iterations {
                break state;
            }
            batch.took(started.elapsed());
        };
        control.check()?;
        gpu.submit("fea_read_x", |encoder| {
            encoder.copy_buffer_to_buffer(&self.x, 0, &self.read_x, 0, (4 * n) as u64);
        })?;
        let x = gpu.read(&self.read_x, (4 * n) as u64)?;
        let residual = if rr0 > 0.0 {
            (f64::from(state[4]).max(0.0) / rr0).sqrt()
        } else {
            0.0
        };
        Ok(InnerSolve {
            x: x.iter().map(|v| f64::from(*v) * scale).collect(),
            iterations: state[7].max(0.0) as usize,
            residual,
            reached: state[6] > 0.5,
        })
    }
}

/// The GPU backend on one device.
struct GpuBackend {
    gpu: Arc<Gpu>,
}

impl ComputeBackend for GpuBackend {
    fn device(&self) -> String {
        self.gpu.name.clone()
    }

    fn precision(&self) -> Precision {
        Precision::Single
    }

    fn shares_memory(&self) -> bool {
        self.gpu.shares_memory
    }

    fn sparse(&self, amg: &Arc<Amg>, control: &Control) -> Result<Box<dyn InnerSolver>, FeaError> {
        control.check()?;
        let gpu = Arc::clone(&self.gpu);
        let (cg, bytes) = gpu.uploading(|| sparse_cg(&gpu, amg))?;
        Ok(Box::new(GpuInner {
            gpu,
            cg: Mutex::new(cg),
            bytes,
        }))
    }

    fn voxel(
        &self,
        system: &Arc<VoxelSystem>,
        control: &Control,
    ) -> Result<Box<dyn InnerSolver>, FeaError> {
        control.check()?;
        let gpu = Arc::clone(&self.gpu);
        let (cg, bytes) = gpu.uploading(|| voxel_cg(&gpu, system))?;
        Ok(Box::new(GpuInner {
            gpu,
            cg: Mutex::new(cg),
            bytes,
        }))
    }
}

/// A system's conjugate gradients on the device.
struct GpuInner {
    gpu: Arc<Gpu>,
    /// One solve at a time (the vectors are the system's own).
    cg: Mutex<Cg>,
    bytes: u64,
}

impl InnerSolver for GpuInner {
    fn solve(
        &self,
        r: &[f64],
        tolerance: f64,
        max_iterations: usize,
        control: &Control,
    ) -> Result<InnerSolve, FeaError> {
        let cg = self
            .cg
            .lock()
            .map_err(|poisoned| Failure::stopped(poisoned.to_string()))?;
        cg.solve(&self.gpu, r, tolerance, max_iterations, control)
    }

    fn memory(&self) -> u64 {
        self.bytes
    }
}

/// A level of the hierarchy on the device: its matrix, prolongator and
/// restriction, its diagonal's inverse, its vectors (the right-hand side
/// and solution of levels below the finest, the residual, the Chebyshev
/// direction) and the bound ρ.
struct LevelBuffers {
    a: Matrix,
    p: Matrix,
    r: Matrix,
    inverse: wgpu::Buffer,
    b: wgpu::Buffer,
    x: wgpu::Buffer,
    t: wgpu::Buffer,
    d: wgpu::Buffer,
    rho: f64,
}

/// The coarsest level on the device.
struct CoarseBuffers {
    rows: usize,
    b: wgpu::Buffer,
    x: wgpu::Buffer,
    solve: CoarseSolve,
}

enum CoarseSolve {
    /// The dense factor: L by columns and by rows, the pivots' inverses.
    Dense {
        lt: wgpu::Buffer,
        l: wgpu::Buffer,
        dinv: wgpu::Buffer,
    },
    /// Chebyshev steps on its matrix.
    Sweeps {
        a: Matrix,
        inverse: wgpu::Buffer,
        t: wgpu::Buffer,
        d: wgpu::Buffer,
        rho: f64,
    },
}

fn inverse_of(diagonal: &[f64]) -> impl Iterator<Item = f64> + '_ {
    diagonal
        .iter()
        .map(|d| if *d > 0.0 { 1.0 / d } else { 0.0 })
}

/// Conjugate gradients of the sparse system with the V-cycle of its
/// hierarchy, and the bytes they hold.
fn sparse_cg(gpu: &Gpu, amg: &Amg) -> Result<(Cg, u64), FeaError> {
    let n = amg.matrix().rows;
    let mut up = Uploads::new(gpu);
    let mut levels = Vec::with_capacity(amg.levels().len());
    for level in amg.levels() {
        let rows = level.a.rows;
        levels.push(LevelBuffers {
            a: up.rect(&level.a)?,
            p: up.rect(&level.p)?,
            r: up.rect(&level.r)?,
            inverse: up.floats("fea_inverse", inverse_of(&level.diagonal))?,
            b: up.zeros("fea_level_b", rows)?,
            x: up.zeros("fea_level_x", rows)?,
            t: up.zeros("fea_level_t", rows)?,
            d: up.zeros("fea_level_d", rows)?,
            rho: level.rho,
        });
    }
    let (coarse_matrix, coarsest) = amg.coarsest();
    let rows = coarse_matrix.rows;
    let solve = match coarsest {
        Coarsest::Dense(dense) if dense.n <= DENSE_MAX => {
            let m = dense.n;
            let lower = |i: usize, k: usize| if k < i { dense.l[i * m + k] } else { 0.0 };
            CoarseSolve::Dense {
                lt: up.floats("fea_coarse_lt", (0..m * m).map(|at| lower(at % m, at / m)))?,
                l: up.floats("fea_coarse_l", (0..m * m).map(|at| lower(at / m, at % m)))?,
                dinv: up.floats(
                    "fea_coarse_pivots",
                    dense
                        .d
                        .iter()
                        .map(|d| if *d != 0.0 { 1.0 / d } else { 0.0 }),
                )?,
            }
        }
        Coarsest::Dense(_) => return Err(too_large()),
        Coarsest::Sweeps(diagonal, rho) => CoarseSolve::Sweeps {
            a: up.rect(coarse_matrix)?,
            inverse: up.floats("fea_coarse_inverse", inverse_of(diagonal))?,
            t: up.zeros("fea_coarse_t", rows)?,
            d: up.zeros("fea_coarse_d", rows)?,
            rho: *rho,
        },
    };
    let coarse = CoarseBuffers {
        rows,
        b: up.zeros("fea_coarse_b", rows)?,
        x: up.zeros("fea_coarse_x", rows)?,
        solve,
    };
    // The operator's matrix: the finest level's, or the coarsest one's
    // when the hierarchy has a single level.
    let single = if levels.is_empty() {
        Some(up.rect(coarse_matrix)?)
    } else {
        None
    };
    let operator = |up: &mut Uploads<'_>, p: &wgpu::Buffer, q: &wgpu::Buffer| {
        let a = levels
            .first()
            .map_or_else(|| single.as_ref(), |level| Some(&level.a));
        a.map(|a| up.spmv(a, 0, p, p, q))
            .into_iter()
            .collect::<Result<Vec<Step>, FeaError>>()
    };
    let precondition = |up: &mut Uploads<'_>, r: &wgpu::Buffer, z: &wgpu::Buffer| {
        let mut steps = Vec::new();
        cycle(up, &levels, &coarse, 0, r, z, &mut steps)?;
        Ok::<_, FeaError>(steps)
    };
    let cg = build_cg(&mut up, n, &operator, &precondition)?;
    Ok((cg, up.bytes))
}

/// The Chebyshev coefficients of a smoothing of `degree` steps on
/// `[0.1 ρ, 1.1 ρ]`: per step `(c1, c2)` of `d = c1 d + c2 D⁻¹ r`.
fn chebyshev(rho: f64, degree: usize) -> Vec<(f64, f64)> {
    let rho = if rho > 0.0 && rho.is_finite() {
        rho
    } else {
        1.0
    };
    let (low, high) = (CHEBYSHEV_LOW * rho, CHEBYSHEV_HIGH * rho);
    let theta = (high + low) / 2.0;
    let delta = (high - low) / 2.0;
    let sigma = theta / delta;
    let mut previous = 1.0 / sigma;
    let mut steps = vec![(0.0, 1.0 / theta)];
    for _ in 1..degree {
        let next = 1.0 / (2.0 * sigma - previous);
        steps.push((next * previous, 2.0 * next / delta));
        previous = next;
    }
    steps
}

/// The steps of a smoothing of `x` towards `A x = b` with the matrix, its
/// inverse diagonal and work vectors `t`, `d`; from zero (`x` is filled
/// first) or from `x` as it is.
#[allow(clippy::too_many_arguments)]
fn smooth(
    up: &Uploads<'_>,
    a: &Matrix,
    inverse: &wgpu::Buffer,
    t: &wgpu::Buffer,
    d: &wgpu::Buffer,
    rho: f64,
    degree: usize,
    b: &wgpu::Buffer,
    x: &wgpu::Buffer,
    from_zero: bool,
    steps: &mut Vec<Step>,
) -> Result<(), FeaError> {
    let n = a.rows;
    let groups = up.gpu.groups(n.div_ceil(GROUP));
    for (k, (c1, c2)) in chebyshev(rho, degree).into_iter().enumerate() {
        let residual = if k == 0 && from_zero {
            steps.push(up.fill(x, n, 0.0)?);
            b
        } else {
            steps.push(up.spmv(a, 2, x, b, t)?);
            t
        };
        steps.push(up.step(
            Kernel::Chebyshev,
            params(n, 0, 0, u32::from(k > 0), [0.0, c1, c2, 0.0]),
            &[inverse, residual, d, x],
            groups,
        )?);
    }
    Ok(())
}

/// The steps of one V-cycle from `level`: `x ≈ A⁻¹ b`.
fn cycle(
    up: &Uploads<'_>,
    levels: &[LevelBuffers],
    coarse: &CoarseBuffers,
    index: usize,
    b: &wgpu::Buffer,
    x: &wgpu::Buffer,
    steps: &mut Vec<Step>,
) -> Result<(), FeaError> {
    let Some(level) = levels.get(index) else {
        match &coarse.solve {
            CoarseSolve::Dense { lt, l, dinv } => steps.push(up.step(
                Kernel::Dense,
                params(coarse.rows, 0, 0, 0, [0.0; 4]),
                &[lt, l, dinv, b, x],
                [1, 1],
            )?),
            CoarseSolve::Sweeps {
                a,
                inverse,
                t,
                d,
                rho,
            } => smooth(
                up,
                a,
                inverse,
                t,
                d,
                *rho,
                2 * COARSEST_SWEEPS,
                b,
                x,
                true,
                steps,
            )?,
        }
        return Ok(());
    };
    let (next_b, next_x) = match levels.get(index + 1) {
        Some(next) => (&next.b, &next.x),
        None => (&coarse.b, &coarse.x),
    };
    smooth(
        up,
        &level.a,
        &level.inverse,
        &level.t,
        &level.d,
        level.rho,
        CHEBYSHEV_DEGREE,
        b,
        x,
        true,
        steps,
    )?;
    steps.push(up.spmv(&level.a, 2, x, b, &level.t)?);
    steps.push(up.spmv(&level.r, 0, &level.t, &level.t, next_b)?);
    cycle(up, levels, coarse, index + 1, next_b, next_x, steps)?;
    steps.push(up.spmv(&level.p, 1, next_x, next_x, x)?);
    smooth(
        up,
        &level.a,
        &level.inverse,
        &level.t,
        &level.d,
        level.rho,
        CHEBYSHEV_DEGREE,
        b,
        x,
        false,
        steps,
    )
}

/// Conjugate gradients of a voxel system preconditioned by its diagonal,
/// and the bytes they hold.
fn voxel_cg(gpu: &Gpu, system: &VoxelSystem) -> Result<(Cg, u64), FeaError> {
    let mut up = Uploads::new(gpu);
    let grid = *system.grid();
    let n = system.dofs();
    let nodes = grid.node_count();
    if u32::try_from(n).is_err() || u32::try_from(grid.cell_count()).is_err() {
        return Err(too_large());
    }
    let element = up.floats("fea_element", system.element().iter().copied())?;
    let factors = up.floats("fea_factors", system.factors().iter().copied())?;
    let held = up.words(
        "fea_held",
        system.held_bits().iter().map(|b| u32::from(*b)).collect(),
    )?;
    let inverse = up.floats("fea_inverse", system.inverse_diagonal().into_iter())?;
    let [nx, ny, nz] = grid.cells;
    let operator = |up: &mut Uploads<'_>, p: &wgpu::Buffer, q: &wgpu::Buffer| {
        Ok::<_, FeaError>(vec![up.step(
            Kernel::Voxel,
            params(nx, ny, nz, 0, [0.0; 4]),
            &[&element, &factors, &held, p, q],
            up.gpu.groups(nodes.div_ceil(GROUP)),
        )?])
    };
    let precondition = |up: &mut Uploads<'_>, r: &wgpu::Buffer, z: &wgpu::Buffer| {
        Ok::<_, FeaError>(vec![up.step(
            Kernel::Jacobi,
            params(n, 0, 0, 0, [0.0; 4]),
            &[&inverse, r, z],
            up.gpu.groups(n.div_ceil(GROUP)),
        )?])
    };
    let cg = build_cg(&mut up, n, &operator, &precondition)?;
    Ok((cg, up.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chebyshev_damps_the_upper_spectrum() {
        // The error after the polynomial, 1 − λ p(λ), stays below 1 in
        // size over (0, 1.1 ρ] and is small over [0.1 ρ, 1.1 ρ].
        let rho = 2.0;
        let steps = chebyshev(rho, 2);
        for k in 1..=110 {
            let lambda = rho * k as f64 / 100.0;
            // One unknown: d and x as the kernel updates them.
            let (mut x, mut d) = (0.0, 0.0);
            for (index, (c1, c2)) in steps.iter().enumerate() {
                let r = 1.0 - lambda * x;
                d = if index == 0 { c2 * r } else { c1 * d + c2 * r };
                x += d;
            }
            let error = (1.0 - lambda * x).abs();
            assert!(error < 1.0, "λ {lambda}: {error}");
            if k >= 10 {
                assert!(error < 0.7, "λ {lambda}: {error}");
            }
        }
    }
}
