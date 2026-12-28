// SPDX-License-Identifier: MIT
//! The flow stepped on the GPU: the CPU's steps ([`crate::cpu`]) as wgpu's
//! compute shaders (`shaders/*.wgsl`) over Vulkan, Metal and DX12.
//!
//! - **One copy.** Every box has one buffer of populations: a cell stores
//!   where it reads ([`crate::lattice`]), so its invocations need no order.
//!   Each kind of step reads the box's parity from a uniform of its own,
//!   made once, and wgpu keeps one dispatch's writes from the next's reads.
//! - **Seams** are the kernels `explode` and `coalesce` over the lists the
//!   tank lays out.
//! - **Forces** are summed over the wall cells at each box's last step and
//!   kept in a buffer of samples, read after a batch.
//! - **Precision** is f32 on both backends. The operations round in
//!   another order, so the flows agree in their mean and forces, not bit
//!   by bit.
//! - **Heat** (mitcad#6431) is stepped by kernels of its own ([`warm`]), opened
//!   when a cooling is first solved: the airflow does not wait for them.

mod shaders;
mod warm;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mitcad_gpu::{Batch, Device, Kept, bytemuck, wgpu};

use self::shaders::Kernel;
use self::warm::Warm;
use crate::backend::{Backend, Macro, Sample, reflect};
use crate::cpu::own_cells;
use crate::error::FlowError;
use crate::lattice::Q;
use crate::tank::{Bound, Entering, Level, SKIP, Tank, WallCell};

/// Invocations per workgroup of the kernels over lists.
const GROUP: usize = 64;
/// The invocations along each side of the step's workgroups.
const SIDE: usize = 4;
/// A wall cell's words (`header.wgsl`).
const WALL_WORDS: usize = 57;
/// The vectors before the first sample, and each sample's.
const SAMPLES_HEAD: usize = 3;
const SAMPLE_VECTORS: usize = 2;
/// The most steps of the outermost box in one submission.
const MOST_STEPS: usize = 256;
/// A submission aims at this long on the device: the caller reads its
/// cancel flag between two, and a system's display keeps up.
const BATCH: Duration = Duration::from_millis(100);

/// An opened GPU with the kernels' pipelines.
pub struct Opened {
    base: Device,
    pipelines: Vec<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
}

impl std::ops::Deref for Opened {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.base
    }
}

static HARDWARE: Kept<Opened> = Kept::new();
static ANY: Kept<Opened> = Kept::new();
/// The same with the heat's kernels.
static WARM_HARDWARE: Kept<Opened> = Kept::new();
static WARM_ANY: Kept<Opened> = Kept::new();

/// What `slot` keeps, opened the first time and again once its device has
/// stopped (mitcad#7295).
fn kept(slot: &Kept<Opened>, software: bool, warm: bool) -> Option<Arc<Opened>> {
    slot.get(|opened| opened.usable(), || open(software, warm))
}

/// The best hardware GPU, opened once; none when there is none.
pub fn hardware() -> Option<Arc<Opened>> {
    kept(&HARDWARE, false, false)
}

/// The best GPU, an emulation on the CPU when there is no other.
pub fn any() -> Option<Arc<Opened>> {
    hardware().or_else(|| kept(&ANY, true, false))
}

/// [`hardware`] for a flow that carries heat.
pub fn warm_hardware() -> Option<Arc<Opened>> {
    kept(&WARM_HARDWARE, false, true)
}

/// [`any`] for a flow that carries heat.
pub fn warm_any() -> Option<Arc<Opened>> {
    warm_hardware().or_else(|| kept(&WARM_ANY, true, true))
}

/// Lets go of a device that stopped, so that its memory is given back
/// before a solve that goes on without it (mitcad#7295).
pub(crate) fn forget_stopped() {
    for slot in [&HARDWARE, &ANY, &WARM_HARDWARE, &WARM_ANY] {
        slot.forget_stopped(|opened| opened.usable());
    }
}

fn open(software: bool, warm: bool) -> Option<Opened> {
    let kernels: &[Kernel] = if warm {
        &Kernel::ALL
    } else {
        &Kernel::ALL[..Kernel::AIRFLOW]
    };
    let buffers = if warm { 8 } else { 6 };
    let suits = |limits: &wgpu::Limits| {
        limits.max_compute_invocations_per_workgroup >= GROUP as u32
            && limits.max_compute_workgroup_size_x >= GROUP as u32
            && limits.max_compute_workgroup_size_z >= SIDE as u32
            && limits.max_compute_workgroup_storage_size >= (2 * 16 * GROUP) as u32
            && limits.max_storage_buffers_per_shader_stage >= buffers
    };
    let made = |device: &Device| {
        let sources: Vec<(&str, String)> = kernels
            .iter()
            .map(|kernel| (kernel.label(), kernel.source()))
            .collect();
        device.kernels(&sources)
    };
    mitcad_gpu::open("flow", software, suits, made)
        .ok()
        .map(|(base, pipelines)| Opened { base, pipelines })
}

/// A dispatch: a kernel with its buffers and workgroups.
struct Step {
    kernel: Kernel,
    bind: wgpu::BindGroup,
    groups: [u32; 3],
}

/// A box on the device.
struct Block {
    f: wgpu::Buffer,
    kinds: wgpu::Buffer,
    walls: wgpu::Buffer,
    back: wgpu::Buffer,
    sums: wgpu::Buffer,
    /// The ghost cells of the box inside it, and their number.
    ghosts: Option<(wgpu::Buffer, usize)>,
    /// By the parity before the step, then without and with the mean.
    step: [[Step; 2]; 2],
    /// By the parity after the last step; none when no body is in it.
    force: Option<[Step; 2]>,
    /// By this box's parity: to and from the box inside it.
    explode: Option<[Step; 2]>,
    coalesce: Option<[Step; 2]>,
    /// Adds its force to the sample.
    total: Step,
    /// By the parity, then without and with the mean.
    uniforms: [[wgpu::Buffer; 2]; 2],
}

/// The GPU backend.
pub struct Gpu<'t> {
    gpu: Arc<Opened>,
    tank: &'t Tank,
    blocks: Vec<Block>,
    /// What enters the outermost box, by its parity.
    enter: Option<[Step; 2]>,
    /// Whether the outermost box has taken an odd number of steps (the
    /// others take an even number in each of its steps).
    odd: bool,
    averaged: usize,
    samples: wgpu::Buffer,
    batch: Batch,
    /// The heat the air carries.
    warm: Option<Warm<'t>>,
    /// Looked at between two submissions (mitcad#6426).
    stop: Option<&'t AtomicBool>,
}

/// A box's uniform (`header.wgsl`, `Level`).
fn uniform(tank: &Tank, index: usize, odd: bool, average: bool) -> [u32; 16] {
    let level = &tank.levels[index];
    let finest = tank.levels[tank.levels.len() - 1].size;
    let cells = level.places.cells.map(|c| c as u32);
    let rates = level.rates;
    let centre = level.centre.map(|c| (c as f32).to_bits());
    [
        cells[0],
        cells[1],
        cells[2],
        u32::from(odd),
        rates.shear.to_bits(),
        rates.third_sum.to_bits(),
        rates.third_difference.to_bits(),
        rates.third_mixed.to_bits(),
        centre[0],
        centre[1],
        centre[2],
        (level.force_scale as f32).to_bits(),
        ((level.force_scale * level.size / finest) as f32).to_bits(),
        u32::from(average),
        level.walls.len() as u32,
        u32::from(index + 1 == tank.levels.len()),
    ]
}

/// Makes the buffers and dispatches of a tank.
struct Making<'g> {
    gpu: &'g Opened,
}

impl Making<'_> {
    fn usage() -> wgpu::BufferUsages {
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC
    }

    fn fits(&self, bytes: usize) -> Result<(), FlowError> {
        if self.gpu.binds(bytes as u64) {
            Ok(())
        } else {
            Err(FlowError::TooLarge)
        }
    }

    /// A buffer of the values, at least four words so that no binding is
    /// empty.
    fn filled<T: bytemuck::Pod>(
        &self,
        label: &str,
        values: &[T],
    ) -> Result<wgpu::Buffer, FlowError> {
        let bytes: &[u8] = bytemuck::cast_slice(values);
        self.fits(bytes.len())?;
        let mut few = [0u8; 16];
        let contents = if bytes.len() < few.len() {
            few[..bytes.len()].copy_from_slice(bytes);
            &few
        } else {
            bytes
        };
        Ok(self.gpu.filled(label, contents, Self::usage())?)
    }

    /// A buffer of zeros (wgpu clears a new buffer before its first use).
    fn zeros(&self, label: &str, bytes: usize) -> Result<wgpu::Buffer, FlowError> {
        let bytes = bytes.max(16);
        self.fits(bytes)?;
        Ok(self.gpu.buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes as u64,
            usage: Self::usage(),
            mapped_at_creation: false,
        })?)
    }

    fn uniform(&self, words: &[u32]) -> Result<wgpu::Buffer, FlowError> {
        Ok(self.gpu.filled(
            "flow_level",
            bytemuck::cast_slice(words),
            wgpu::BufferUsages::UNIFORM,
        )?)
    }

    /// A dispatch of `kernel` with its buffers at bindings 0, 1, 2, …
    fn step(&self, kernel: Kernel, buffers: &[&wgpu::Buffer], groups: [u32; 3]) -> Step {
        let entries: Vec<wgpu::BindGroupEntry<'_>> = buffers
            .iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource: buffer.as_entire_binding(),
            })
            .collect();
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

    /// The workgroups over a list.
    fn over(&self, items: usize) -> [u32; 3] {
        let [x, y] = self.gpu.groups(items.div_ceil(GROUP));
        [x, y, 1]
    }
}

/// The workgroups over a box's cells without its outermost layer.
fn over_cells(level: &Level) -> [u32; 3] {
    level.places.cells.map(|c| (c - 2).div_ceil(SIDE) as u32)
}

/// The words of a box's wall cells (`header.wgsl`).
fn wall_words(walls: &[WallCell]) -> Vec<u32> {
    let mut words = Vec::with_capacity(WALL_WORDS * walls.len());
    for wall in walls {
        words.extend(wall.q.iter().map(|v| v.to_bits()));
        words.extend(wall.add.iter().map(|v| v.to_bits()));
        words.extend([wall.cell, wall.body, u32::from(wall.ghost)]);
    }
    words
}

/// The words of what enters the outermost box (`enter.wgsl`).
fn bound_words(bounds: &[Bound]) -> Vec<[u32; 4]> {
    bounds
        .iter()
        .map(|b| {
            let (kind, value) = match b.from {
                Entering::Far(value) => (0, value.to_bits()),
                Entering::Outlet(upstream) => (1, upstream),
                Entering::Pressure => (2, 0),
                Entering::Copy(from) => (3, from),
            };
            [b.cell, b.along, kind, value]
        })
        .collect()
}

impl<'t> Gpu<'t> {
    /// Copies the tank's first state to the device;
    /// [`FlowError::TooLarge`] when it does not hold it.
    pub fn new(gpu: Arc<Opened>, tank: &'t Tank) -> Result<Self, FlowError> {
        Self::new_until(gpu, tank, None)
    }

    /// [`Gpu::new`] that looks at `stop` between the boxes it copies and
    /// then between two submissions of steps (mitcad#6426): set, it ends
    /// with [`FlowError::Cancelled`], and so does [`Backend::run`] after the
    /// submission on the device, whose steps are whole.
    pub fn new_until(
        gpu: Arc<Opened>,
        tank: &'t Tank,
        stop: Option<&'t AtomicBool>,
    ) -> Result<Self, FlowError> {
        let make = Making { gpu: &gpu };
        let stopped = || stop.is_some_and(|flag| flag.load(Ordering::Relaxed));
        let (blocks, enter, samples) = gpu.uploading(|| make.tank(tank, &stopped))?;
        Ok(Self {
            tank,
            blocks,
            enter,
            odd: false,
            averaged: 0,
            samples,
            batch: Batch::new(1, MOST_STEPS, BATCH),
            warm: None,
            gpu,
            stop,
        })
    }

    fn dispatch(&self, pass: &mut wgpu::ComputePass<'_>, step: &Step) {
        pass.set_pipeline(&self.gpu.pipelines[step.kernel as usize].0);
        pass.set_bind_group(0, &step.bind, &[]);
        pass.dispatch_workgroups(step.groups[0], step.groups[1], step.groups[2]);
    }

    /// One step of box `index` with the two steps of the box inside it
    /// ([`crate::cpu::Cpu`], `advance`).
    fn advance(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        index: usize,
        odd: bool,
        last: bool,
        average: bool,
    ) {
        let block = &self.blocks[index];
        let parity = usize::from(odd);
        if index == 0
            && let Some(enter) = &self.enter
        {
            self.dispatch(pass, &enter[parity]);
        }
        let warm = self.warm.as_ref();
        if index == 0
            && let Some(edges) = warm.and_then(|warm| warm.edges.as_ref())
        {
            self.dispatch(pass, &edges[parity]);
        }
        let heat = warm.map(|warm| &warm.blocks[index]);
        if let (Some(explode), Some(coalesce)) = (&block.explode, &block.coalesce) {
            self.dispatch(pass, &explode[parity]);
            if let Some(explode) = heat.and_then(|heat| heat.explode.as_ref()) {
                self.dispatch(pass, &explode[parity]);
            }
            self.advance(pass, index + 1, false, false, average);
            self.advance(pass, index + 1, true, last, average);
            self.dispatch(pass, &coalesce[parity]);
        }
        let averaged = usize::from(last && average);
        if let Some(heat) = heat {
            if let Some(seam) = &heat.seam {
                self.dispatch(pass, &seam[parity]);
            }
            self.dispatch(pass, &heat.heat[parity][averaged]);
            self.dispatch(pass, &heat.step[parity][averaged]);
        } else {
            self.dispatch(pass, &block.step[parity][averaged]);
        }
        if last && let Some(force) = &block.force {
            self.dispatch(pass, &force[1 - parity]);
        }
    }

    /// Submits `steps` steps and reads their samples.
    fn submit(
        &mut self,
        steps: usize,
        average: bool,
        samples: &mut Vec<Sample>,
    ) -> Result<(), FlowError> {
        self.gpu
            .queue
            .write_buffer(&self.samples, 0, bytemuck::cast_slice(&[0f32; 4]));
        let vectors = SAMPLES_HEAD + SAMPLE_VECTORS * steps;
        let bytes = 16 * vectors as u64;
        let staging = self.staging(bytes)?;
        self.gpu.submit("flow_steps", |encoder| {
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("flow_steps"),
                    timestamp_writes: None,
                });
                let mut odd = self.odd;
                for _ in 0..steps {
                    self.advance(&mut pass, 0, odd, true, average);
                    for block in &self.blocks {
                        self.dispatch(&mut pass, &block.total);
                    }
                    odd = !odd;
                }
            }
            encoder.copy_buffer_to_buffer(&self.samples, 0, &staging, 0, bytes);
        })?;
        self.odd ^= steps % 2 == 1;
        let values = self.gpu.read(&staging, bytes)?;
        let part = |vector: usize| {
            let at = 4 * vector;
            [0, 1, 2].map(|d| f64::from(values[at + d]))
        };
        samples.extend((0..steps).map(|k| Sample {
            force: part(SAMPLES_HEAD + SAMPLE_VECTORS * k),
            torque: part(SAMPLES_HEAD + SAMPLE_VECTORS * k + 1),
        }));
        Ok(())
    }

    fn staging(&self, bytes: u64) -> Result<wgpu::Buffer, FlowError> {
        Ok(self.gpu.buffer(&wgpu::BufferDescriptor {
            label: Some("flow_read"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })?)
    }

    /// Reads a buffer of four values per place as a box's own cells.
    fn read_cells(
        &self,
        index: usize,
        buffer: &wgpu::Buffer,
        gather: Option<&Step>,
        scale: f32,
    ) -> Result<Vec<Macro>, FlowError> {
        let level = &self.tank.levels[index];
        let bytes = 16 * level.places.count() as u64;
        let staging = self.staging(bytes)?;
        self.gpu.submit("flow_read", |encoder| {
            if let Some(gather) = gather {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("flow_gather"),
                    timestamp_writes: None,
                });
                self.dispatch(&mut pass, gather);
            }
            encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes);
        })?;
        let values = self.gpu.read(&staging, bytes)?;
        let cells = values.as_chunks::<4>().0;
        Ok(own_cells(level, |cell| {
            if level.kinds[cell] == SKIP {
                [0.0; 4]
            } else {
                cells[cell].map(|v| v * scale)
            }
        }))
    }
}

type Made = (Vec<Block>, Option<[Step; 2]>, wgpu::Buffer);

impl Making<'_> {
    fn tank(&self, tank: &Tank, stopped: &dyn Fn() -> bool) -> Result<Made, FlowError> {
        // Refused before anything is copied.
        for level in &tank.levels {
            self.fits(4 * Q * level.places.count())?;
        }
        let samples = self.zeros(
            "flow_samples",
            16 * (SAMPLES_HEAD + SAMPLE_VECTORS * MOST_STEPS),
        )?;
        let mut blocks: Vec<Block> = Vec::with_capacity(tank.levels.len());
        for (index, level) in tank.levels.iter().enumerate() {
            let count = level.places.count();
            let first = tank
                .first_until(index, stopped)
                .ok_or(FlowError::Cancelled)?;
            // What the walls send back of the first state.
            let mut back = Vec::with_capacity(level.walls.len());
            for wall in &level.walls {
                let cell = wall.cell as usize;
                let f: [f32; Q] =
                    std::array::from_fn(|i| first[level.places.leaving(false, cell, i)]);
                back.push(reflect(wall, &f, &f));
            }
            if stopped() {
                return Err(FlowError::Cancelled);
            }
            let f = self.filled("flow_populations", &first)?;
            drop(first);
            let kinds = self.filled("flow_kinds", &level.kinds)?;
            let walls = self.filled("flow_walls", &wall_words(&level.walls))?;
            let back = self.filled("flow_back", back.as_flattened())?;
            let sums = self.zeros("flow_mean", 16 * count)?;
            let of = |odd, average| self.uniform(&uniform(tank, index, odd, average));
            let uniforms = [
                [of(false, false)?, of(false, true)?],
                [of(true, false)?, of(true, true)?],
            ];
            let over = over_cells(level);
            let step = [0, 1].map(|odd: usize| {
                [0, 1].map(|average: usize| {
                    self.step(
                        Kernel::Step,
                        &[&uniforms[odd][average], &f, &kinds, &walls, &back, &sums],
                        over,
                    )
                })
            });
            let partials = self.zeros("flow_partials", 32 * level.walls.len().div_ceil(GROUP))?;
            let force = level.walls.iter().any(|w| w.body != 0).then(|| {
                [0, 1].map(|odd: usize| {
                    self.step(
                        Kernel::Force,
                        &[&uniforms[odd][0], &f, &walls, &back, &partials],
                        self.over(level.walls.len()),
                    )
                })
            });
            let total = self.step(
                Kernel::Total,
                &[&uniforms[0][0], &partials, &samples],
                [1, 1, 1],
            );
            // The seam to the box around this one.
            if let Some(outer) = index.checked_sub(1) {
                let around = &mut blocks[outer];
                let ghosts: Vec<[u32; 3]> = level
                    .explode
                    .iter()
                    .map(|e| {
                        let bits =
                            u32::from(e.half) | u32::from(e.lower) << 3 | u32::from(e.upper) << 6;
                        [e.ghost, e.outer, bits]
                    })
                    .collect();
                let beside: Vec<[u32; 3]> = level
                    .coalesce
                    .iter()
                    .map(|c| [c.outer, c.ghosts, c.mask])
                    .collect();
                let ghosts_buffer = self.filled("flow_ghosts", ghosts.as_flattened())?;
                let beside_buffer = self.filled("flow_beside", beside.as_flattened())?;
                // The box around by its parity, this one always even.
                let pair = |odd| {
                    let mut words = uniform(tank, outer, odd, false).to_vec();
                    words.extend(uniform(tank, index, false, false));
                    self.uniform(&words)
                };
                let pairs = [pair(false)?, pair(true)?];
                around.explode = Some([0, 1].map(|odd: usize| {
                    self.step(
                        Kernel::Explode,
                        &[
                            &pairs[odd],
                            &around.f,
                            &f,
                            &ghosts_buffer,
                            &kinds,
                            &walls,
                            &back,
                        ],
                        self.over(ghosts.len()),
                    )
                }));
                around.coalesce = Some([0, 1].map(|odd: usize| {
                    self.step(
                        Kernel::Coalesce,
                        &[&pairs[odd], &around.f, &f, &beside_buffer],
                        self.over(beside.len()),
                    )
                }));
                around.ghosts = Some((ghosts_buffer, ghosts.len()));
            }
            blocks.push(Block {
                f,
                kinds,
                walls,
                back,
                sums,
                ghosts: None,
                step,
                force,
                explode: None,
                coalesce: None,
                total,
                uniforms,
            });
        }
        let enter = if tank.bounds.is_empty() {
            None
        } else {
            let words = bound_words(&tank.bounds);
            let bounds = self.filled("flow_bounds", words.as_flattened())?;
            let outermost = &blocks[0];
            Some([0, 1].map(|odd: usize| {
                self.step(
                    Kernel::Enter,
                    &[&outermost.uniforms[odd][0], &outermost.f, &bounds],
                    self.over(words.len()),
                )
            }))
        };
        Ok((blocks, enter, samples))
    }
}

impl Backend for Gpu<'_> {
    fn device(&self) -> String {
        self.gpu.name.clone()
    }

    fn run(
        &mut self,
        steps: usize,
        average: bool,
        samples: &mut Vec<Sample>,
    ) -> Result<(), FlowError> {
        let mut left = steps;
        while left > 0 {
            if self.stop.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(FlowError::Cancelled);
            }
            let now = self.batch.size().min(left);
            let began = Instant::now();
            self.submit(now, average, samples)?;
            self.averaged += if average { now } else { 0 };
            if now == self.batch.size() {
                self.batch.took(began.elapsed());
            }
            left -= now;
        }
        Ok(())
    }

    fn restart_mean(&mut self) -> Result<(), FlowError> {
        self.averaged = 0;
        Ok(self.gpu.submit("flow_clear", |encoder| {
            for block in &self.blocks {
                encoder.clear_buffer(&block.sums, 0, None);
            }
            for block in self.warm.iter().flat_map(|warm| &warm.blocks) {
                encoder.clear_buffer(&block.sums, 0, None);
            }
        })?)
    }

    fn now(&mut self, level: usize) -> Result<Vec<Macro>, FlowError> {
        let block = &self.blocks[level];
        let bytes = 16 * self.tank.levels[level].places.count();
        let make = Making { gpu: &self.gpu };
        let flow = make.zeros("flow_now", bytes)?;
        // Only the outermost box is ever left after an odd step.
        let parity = usize::from(level == 0 && self.odd);
        let gather = make.step(
            Kernel::Gather,
            &[&block.uniforms[parity][0], &block.f, &block.kinds, &flow],
            over_cells(&self.tank.levels[level]),
        );
        self.read_cells(level, &flow, Some(&gather), 1.0)
    }

    fn mean(&mut self, level: usize) -> Result<Vec<Macro>, FlowError> {
        if self.averaged == 0 {
            return self.now(level);
        }
        let scale = 1.0 / self.averaged as f32;
        self.read_cells(level, &self.blocks[level].sums, None, scale)
    }
}
