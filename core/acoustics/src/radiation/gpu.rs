// SPDX-License-Identifier: MIT
//! The products on the GPU: the kernel at the centroids for every pair, in
//! single precision (many devices have no other), worked out anew for each
//! product. The device keeps the places, the normals and two vectors: 64
//! bytes for each element and image, some 10 MB at 20 kHz, so its memory and
//! the size of its buffers never limit the box.
//!
//! **Precision:** single precision leaves a relative error of some 1e-5 in
//! a product, the goal of 0.05 dB between the ways is 6e-3 (`lanes` has the
//! reasons). The near integrals and the iteration itself are in double on
//! the CPU. The iteration checks the residual by the same products, and in
//! double on the CPU where they do not reach its goal (`iterate`).
//!
//! **Time:** the pairs are cut into tiles of rows by sources, a dispatch
//! each. The first submission is one tile, the next follow the time it took
//! ([`Batch`]), so that no submission comes near the time after which a
//! driver stops the device (2 s on Windows) and a cancel is seen several
//! times a second.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use mitcad_gpu::{Batch, Device, Kept, bytemuck, wgpu};

use super::assemble::{Far, Flat, Side};
use super::kernel::Waves;
use crate::Complex;
use crate::control::Brake;
use crate::error::AcousticsError;

/// Invocations of a workgroup.
const GROUP: usize = 256;
/// The rows and the sources of a tile.
const ROWS: usize = 16 * GROUP;
const COLUMNS: usize = 4096;
/// A submission aims at this long on the device.
const AIM: Duration = Duration::from_millis(100);
/// The most tiles of one.
const MOST: usize = 2048;

const SOURCE: &str = include_str!("shaders/product.wgsl");

/// An opened GPU with the product's kernel.
pub(super) struct Gpu {
    device: Device,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

static HARDWARE: Kept<Gpu> = Kept::new();
static SOFTWARE: Kept<Gpu> = Kept::new();
static FAILURE: Mutex<Option<String>> = Mutex::new(None);

/// The best hardware GPU, or with `software` any adapter that computes.
pub(super) fn open(software: bool) -> Option<Arc<Gpu>> {
    let usable = |gpu: &Gpu| gpu.device.usable();
    match HARDWARE.get(usable, || opened(false)) {
        Some(gpu) => Some(gpu),
        None if software => SOFTWARE.get(usable, || opened(true)),
        None => None,
    }
}

/// Lets go of a device that stopped.
pub(super) fn forget_stopped() {
    for kept in [&HARDWARE, &SOFTWARE] {
        kept.forget_stopped(|gpu| gpu.device.usable());
    }
}

/// Why an adapter that was there could not be used, for the log.
pub(super) fn failure() -> Option<String> {
    let failure = FAILURE.lock().unwrap_or_else(PoisonError::into_inner);
    failure.clone()
}

fn opened(software: bool) -> Option<Gpu> {
    let suits = |limits: &wgpu::Limits| {
        limits.max_compute_invocations_per_workgroup >= GROUP as u32
            && limits.max_compute_workgroup_size_x >= GROUP as u32
            && limits.max_storage_buffers_per_shader_stage >= 3
    };
    let kernels = |device: &Device| device.kernels(&[("acoustics_product", SOURCE.to_owned())]);
    match mitcad_gpu::open("acoustics", software, suits, kernels) {
        Ok((device, kernels)) => {
            let (pipeline, layout) = kernels.into_iter().next()?;
            Some(Gpu {
                device,
                pipeline,
                layout,
            })
        }
        Err(why) => {
            if why.is_some() {
                *FAILURE.lock().unwrap_or_else(PoisonError::into_inner) = why;
            }
            None
        }
    }
}

impl Gpu {
    pub(super) fn name(&self) -> String {
        self.device.name.clone()
    }
}

/// One system's sources on the device.
pub(super) struct OnGpu {
    gpu: Arc<Gpu>,
    count: usize,
    sources: usize,
    waves: Waves,
    geometry: wgpu::Buffer,
    x: wgpu::Buffer,
    y: wgpu::Buffer,
    staging: wgpu::Buffer,
    /// How many tiles a submission has, learnt from the ones before.
    batch: Batch,
}

impl OnGpu {
    pub(super) fn new(gpu: Arc<Gpu>, flat: &Flat, waves: Waves) -> Result<Self, AcousticsError> {
        let (count, sources) = (flat.count, flat.places.len());
        let mut geometry: Vec<[f32; 4]> = Vec::with_capacity(2 * sources);
        for (place, normal) in flat.places.iter().zip(&flat.normals) {
            geometry.push(*place);
            geometry.push(*normal);
        }
        let device = &gpu.device;
        if !device.binds(32 * sources as u64) {
            return Err(mitcad_gpu::Failure::TooLarge.into());
        }
        let storage = wgpu::BufferUsages::STORAGE;
        let vector = |label: &str, usage| {
            device.buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 8 * count as u64,
                usage,
                mapped_at_creation: false,
            })
        };
        let made = device.uploading(|| -> Result<_, mitcad_gpu::Failure> {
            Ok((
                device.filled(
                    "acoustics_sources",
                    bytemuck::cast_slice(&geometry),
                    storage,
                )?,
                vector("acoustics_x", storage | wgpu::BufferUsages::COPY_DST)?,
                vector(
                    "acoustics_y",
                    storage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                )?,
                vector(
                    "acoustics_read",
                    wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                )?,
            ))
        });
        let (geometry, x, y, staging) = made?;
        Ok(Self {
            gpu,
            count,
            sources,
            waves,
            geometry,
            x,
            y,
            staging,
            batch: Batch::new(1, MOST, AIM),
        })
    }

    /// The tiles' uniforms in one buffer, and where each begins.
    fn tiles(&self, side: Side) -> Result<Vec<(wgpu::BindGroup, u32)>, AcousticsError> {
        let device = &self.gpu.device;
        let step = device.limits.min_uniform_buffer_offset_alignment as usize;
        let words = 32usize.next_multiple_of(step.max(32)) / 4;
        let mut uniforms: Vec<u32> = Vec::new();
        let mut rows = Vec::new();
        for first_row in (0..self.count).step_by(ROWS) {
            let end_row = (first_row + ROWS).min(self.count);
            for first in (0..self.sources).step_by(COLUMNS) {
                let end = (first + COLUMNS).min(self.sources);
                uniforms.extend([
                    first_row as u32,
                    end_row as u32,
                    first as u32,
                    end as u32,
                    self.count as u32,
                    match side {
                        Side::Pressure => 0,
                        Side::Speed => 1,
                    },
                    (self.waves.k as f32).to_bits(),
                    (self.waves.beta as f32).to_bits(),
                ]);
                uniforms.resize(uniforms.len().next_multiple_of(words), 0);
                rows.push((end_row - first_row) as u32);
            }
        }
        let buffer = device.filled(
            "acoustics_tiles",
            bytemuck::cast_slice(&uniforms),
            wgpu::BufferUsages::UNIFORM,
        )?;
        let groups = rows.iter().enumerate().map(|(tile, rows)| {
            let uniform = wgpu::BufferBinding {
                buffer: &buffer,
                offset: 4 * (tile * words) as u64,
                size: wgpu::BufferSize::new(32),
            };
            let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
            let group = device.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("acoustics_tile"),
                layout: &self.gpu.layout,
                entries: &[
                    entry(0, wgpu::BindingResource::Buffer(uniform)),
                    entry(1, self.geometry.as_entire_binding()),
                    entry(2, self.x.as_entire_binding()),
                    entry(3, self.y.as_entire_binding()),
                ],
            });
            (group, rows.div_ceil(GROUP as u32))
        });
        Ok(groups.collect())
    }
}

impl Far for OnGpu {
    fn product(
        &mut self,
        side: Side,
        x: &[Complex],
        brake: Brake<'_>,
    ) -> Result<Vec<Complex>, AcousticsError> {
        let gpu = Arc::clone(&self.gpu);
        let device = &gpu.device;
        let values: Vec<[f32; 2]> = x.iter().map(|v| [v.re as f32, v.im as f32]).collect();
        let zeros = vec![[0f32; 2]; self.count];
        device
            .queue
            .write_buffer(&self.x, 0, bytemuck::cast_slice(&values));
        device
            .queue
            .write_buffer(&self.y, 0, bytemuck::cast_slice(&zeros));
        let bytes = 8 * self.count as u64;
        let tiles = self.tiles(side)?;
        let mut done = 0;
        loop {
            brake.check()?;
            let started = Instant::now();
            let some = self.batch.size().min(tiles.len() - done);
            let last = done + some == tiles.len();
            // Every submission reads: a whole vector at the end, a word
            // before it, to know that its work is done.
            let read = if last { bytes } else { 8 };
            device.submit("acoustics_product", |encoder| {
                {
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("acoustics_product"),
                        timestamp_writes: None,
                    });
                    pass.set_pipeline(&gpu.pipeline);
                    for (group, count) in &tiles[done..done + some] {
                        pass.set_bind_group(0, group, &[]);
                        pass.dispatch_workgroups(*count, 1, 1);
                    }
                }
                encoder.copy_buffer_to_buffer(&self.y, 0, &self.staging, 0, read);
            })?;
            let values = device.read(&self.staging, read)?;
            done += some;
            if last {
                return Ok(values
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[re, im]| Complex::new(f64::from(*re), f64::from(*im)))
                    .collect());
            }
            self.batch.took(started.elapsed());
        }
    }

    fn device(&self) -> String {
        self.gpu.name()
    }
}

#[cfg(test)]
mod tests {
    use super::SOURCE;

    /// The kernel parses and validates as wgpu's shader compiler takes it,
    /// without a GPU.
    #[test]
    fn the_kernel_compiles() {
        let module = naga::front::wgsl::parse_str(SOURCE)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SOURCE)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .expect("a valid kernel");
        assert_eq!(module.entry_points.len(), 1);
    }
}
