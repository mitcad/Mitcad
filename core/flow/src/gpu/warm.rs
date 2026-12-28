// SPDX-License-Identifier: MIT
//! The heat stepped on the GPU beside the flow (mitcad#6431): the CPU's steps
//! ([`crate::heat_cpu`]) as kernels over the same lists. The temperatures have
//! two buffers, read and written in turns by the box's parity; the velocities
//! have one, which a box's flow step leaves for its next heat step.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_gpu::{bytemuck, wgpu};

use super::shaders::Kernel;
use super::{Block, Gpu, Making, Opened, SIDE, Step, over_cells};
use crate::backend::{Heat, Macro};
use crate::error::FlowError;
use crate::heat::{Beyond, CELL_WORDS, Edge, HeatCell, HeatLevel, MOST_ZONES, Push, WarmTank};
use crate::heat_cpu::own_values;
use crate::tank::Level;

/// A box's heat on the device.
pub(super) struct WarmBlock {
    /// By the parity: the temperatures now.
    t: [wgpu::Buffer; 2],
    pub sums: wgpu::Buffer,
    /// Of the box inside it.
    registers: wgpu::Buffer,
    air: wgpu::Buffer,
    /// By the parity before the step, then without and with the mean.
    pub heat: [[Step; 2]; 2],
    pub step: [[Step; 2]; 2],
    /// To the box inside it, by this box's parity.
    pub explode: Option<[Step; 2]>,
    /// To the registers of the box around it, by this box's parity.
    pub seam: Option<[Step; 2]>,
}

/// The heat of a tank on the device.
pub(super) struct Warm<'t> {
    tank: &'t WarmTank,
    pub blocks: Vec<WarmBlock>,
    /// The places around the outermost box, by its parity.
    pub edges: Option<[Step; 2]>,
    /// By the finest box's parity.
    given: [Step; 2],
    given_values: wgpu::Buffer,
    shift: [Step; 2],
    shifts: wgpu::Buffer,
    pick: Option<Step>,
    picked: wgpu::Buffer,
    /// The finest box's lift and openings.
    lifting: wgpu::Buffer,
}

/// A box's uniform (`heat_header.wgsl`, `Heat`).
fn uniform(level: &Level, heat: &HeatLevel, average: bool) -> [u32; 8] {
    let cells = level.places.cells.map(|c| c as u32);
    [
        cells[0],
        cells[1],
        cells[2],
        u32::from(average),
        heat.alpha.to_bits(),
        heat.ambient.to_bits(),
        heat.solids as u32,
        heat.seams.len() as u32,
    ]
}

/// The lift of a kelvin and what the openings do (`pushed.wgsl`, `Lift`).
fn lifting(lift: [f32; 3], pushes: &[Push]) -> Vec<f32> {
    let mut words = vec![0.0; 4 * (MOST_ZONES + 1)];
    words[..3].copy_from_slice(&lift);
    for (words, push) in words[4..].as_chunks_mut::<4>().0.iter_mut().zip(pushes) {
        words[..3].copy_from_slice(&push.along);
        words[3] = push.resistance;
    }
    words
}

/// The words of the records (`heat_header.wgsl`).
fn record_words(cells: &[HeatCell]) -> Vec<u32> {
    let mut words = Vec::with_capacity(CELL_WORDS * cells.len());
    for own in cells {
        words.extend([own.cell, own.bits, own.body, own.seam]);
        words.extend(own.through.map(f32::to_bits));
        words.extend([own.source, own.loss, own.capacity].map(f32::to_bits));
    }
    words
}

/// The words of the outermost box's places (`heat_edges.wgsl`).
fn edge_words(edges: &[Edge]) -> Vec<[u32; 4]> {
    edges
        .iter()
        .map(|edge| {
            let (beyond, value) = match edge.beyond {
                Beyond::Copy => (0, 0.0f32),
                Beyond::Open => (1, 0.0),
                Beyond::Wall(value) => (2, value),
            };
            [
                edge.place,
                edge.from,
                edge.face | beyond << 3,
                value.to_bits(),
            ]
        })
        .collect()
}

impl Making<'_> {
    /// A uniform that is written again.
    fn changing(&self, words: &[f32]) -> Result<wgpu::Buffer, FlowError> {
        Ok(self.gpu.filled(
            "flow_lift",
            bytemuck::cast_slice(words),
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        )?)
    }

    /// The heat's buffers and dispatches beside the flow's;
    /// [`FlowError::Cancelled`] once `stopped` says so.
    fn warm<'t>(
        &self,
        tank: &'t WarmTank,
        flow: &[Block],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Warm<'t>, FlowError> {
        let finest = tank.heat.len() - 1;
        let mut blocks: Vec<WarmBlock> = Vec::with_capacity(tank.heat.len());
        let mut last = None;
        for (index, heat) in tank.heat.iter().enumerate() {
            if stopped() {
                return Err(FlowError::Cancelled);
            }
            let level = &tank.tank.levels[index];
            let around = &flow[index];
            let first = tank.first_heat(index);
            let t = [
                self.filled("flow_heat", &first)?,
                self.filled("flow_heat", &first)?,
            ];
            let air = tank
                .tank
                .first_until(index, stopped)
                .and_then(|first| tank.first_air_until(index, &first, stopped))
                .ok_or(FlowError::Cancelled)?;
            let air = self.filled("flow_air", air.as_flattened())?;
            let kinds = self.filled("flow_heat_kinds", &heat.kinds)?;
            let records = self.filled("flow_heat_cells", &record_words(&heat.cells))?;
            let sums = self.zeros("flow_heat_mean", 4 * level.places.count())?;
            let sides = tank
                .heat
                .get(index + 1)
                .map_or(0, |inner| inner.seams.len());
            let registers = self.zeros("flow_heat_seams", 4 * sides)?;
            let uniforms = [
                self.uniform(&uniform(level, heat, false))?,
                self.uniform(&uniform(level, heat, true))?,
            ];
            let zones: Vec<Push> = if index == finest {
                tank.zones.iter().map(|zone| zone.push).collect()
            } else {
                Vec::new()
            };
            let lift = self.changing(&lifting(heat.lift, &zones))?;
            // Every place, the layers around the box too: what they hold is kept.
            let all = level.places.cells.map(|c| c.div_ceil(SIDE) as u32);
            let stepped = [0, 1].map(|odd: usize| {
                [0, 1].map(|average: usize| {
                    self.step(
                        Kernel::Heat,
                        &[
                            &uniforms[average],
                            &t[odd],
                            &air,
                            &kinds,
                            &records,
                            &t[1 - odd],
                            &registers,
                            &sums,
                        ],
                        all,
                    )
                })
            });
            let step = [0, 1].map(|odd: usize| {
                [0, 1].map(|average: usize| {
                    self.step(
                        Kernel::PushedStep,
                        &[
                            &around.uniforms[odd][average],
                            &around.f,
                            &around.kinds,
                            &around.walls,
                            &around.back,
                            &around.sums,
                            &t[1 - odd],
                            &air,
                            &lift,
                        ],
                        over_cells(level),
                    )
                })
            });
            let mut seam = None;
            if let Some(outer) = index.checked_sub(1) {
                let words: Vec<[u32; 2]> = heat.seams.iter().map(|s| [s.cell, s.face]).collect();
                let pieces = self.filled("flow_heat_sides", words.as_flattened())?;
                let outer_block = &mut blocks[outer];
                seam = Some([0, 1].map(|odd: usize| {
                    self.step(
                        Kernel::HeatSeam,
                        &[&uniforms[0], &t[odd], &air, &pieces, &outer_block.registers],
                        self.over(words.len()),
                    )
                }));
                if let Some((ghosts, count)) = &flow[outer].ghosts {
                    let cells = tank.tank.levels[outer].places.cells.map(|c| c as u32);
                    let sizes = self.uniform(&[cells[0], cells[1], cells[2], 0])?;
                    // This box is always even when the one around it hands over.
                    outer_block.explode = Some([0, 1].map(|odd: usize| {
                        self.step(
                            Kernel::HeatExplode,
                            &[
                                &sizes,
                                &outer_block.t[odd],
                                &outer_block.air,
                                ghosts,
                                &t[0],
                                &air,
                            ],
                            self.over(*count),
                        )
                    }));
                }
            }
            if index == finest {
                last = Some((records, uniforms, lift));
            }
            blocks.push(WarmBlock {
                t,
                sums,
                registers,
                air,
                heat: stepped,
                step,
                explode: None,
                seam,
            });
        }
        let Some((records, [plain, _], lifting)) = last else {
            return Err(FlowError::Setup("there is no box of cells".to_owned()));
        };
        let edges = if tank.heat[0].edges.is_empty() {
            None
        } else {
            let words = edge_words(&tank.heat[0].edges);
            let places = self.filled("flow_heat_edges", words.as_flattened())?;
            let outermost = &blocks[0];
            Some([0, 1].map(|odd: usize| {
                self.step(
                    Kernel::HeatEdges,
                    &[&places, &outermost.t[odd], &outermost.air],
                    self.over(words.len()),
                )
            }))
        };
        let own = &blocks[finest];
        let solids = tank.heat[finest].solids;
        let given_values = self.zeros("flow_heat_given", 16 * solids)?;
        let given = [0, 1].map(|odd: usize| {
            self.step(
                Kernel::HeatGiven,
                &[&plain, &records, &own.t[odd], &given_values],
                self.over(solids),
            )
        });
        let shifts = self.zeros("flow_heat_shifts", 4 * tank.counts.len())?;
        let shift = [0, 1].map(|odd: usize| {
            self.step(
                Kernel::HeatShift,
                &[&plain, &records, &shifts, &own.t[odd]],
                self.over(solids),
            )
        });
        let places: Vec<u32> = tank.zones.iter().flat_map(|z| &z.cells).copied().collect();
        let picked = self.zeros("flow_openings_air", 16 * places.len())?;
        let pick = if places.is_empty() {
            None
        } else {
            let list = self.filled("flow_openings", &places)?;
            Some(self.step(
                Kernel::HeatPick,
                &[&list, &own.air, &picked],
                self.over(places.len()),
            ))
        };
        Ok(Warm {
            tank,
            blocks,
            edges,
            given,
            given_values,
            shift,
            shifts,
            pick,
            picked,
            lifting,
        })
    }
}

impl<'t> Gpu<'t> {
    /// A tank with heat; `gpu`: opened with the heat's kernels
    /// ([`super::warm_hardware`]).
    pub fn warm(gpu: Arc<Opened>, tank: &'t WarmTank) -> Result<Self, FlowError> {
        Self::warm_until(gpu, tank, None)
    }

    /// [`Gpu::warm`] that looks at `stop` while it fills the boxes' flow and
    /// heat, and then between two submissions of steps, as
    /// [`Gpu::new_until`] does (mitcad#7126).
    pub fn warm_until(
        gpu: Arc<Opened>,
        tank: &'t WarmTank,
        stop: Option<&'t AtomicBool>,
    ) -> Result<Self, FlowError> {
        let mut made = Self::new_until(gpu.clone(), &tank.tank, stop)?;
        let make = Making { gpu: &gpu };
        let stopped = || stop.is_some_and(|flag| flag.load(Ordering::Relaxed));
        let warm = gpu.uploading(|| make.warm(tank, &made.blocks, &stopped))?;
        made.warm = Some(warm);
        Ok(made)
    }

    fn heat(&self) -> Result<&Warm<'t>, FlowError> {
        self.warm
            .as_ref()
            .ok_or_else(|| FlowError::Setup("this flow carries no heat".to_owned()))
    }

    /// The parity of a box: only the outermost is ever left after an odd step.
    fn parity(&self, level: usize) -> usize {
        usize::from(level == 0 && self.odd)
    }

    /// Runs a dispatch, if any, and reads a buffer's first `bytes`.
    fn fetch(
        &self,
        step: Option<&Step>,
        buffer: &wgpu::Buffer,
        bytes: usize,
    ) -> Result<Vec<f32>, FlowError> {
        if bytes == 0 {
            return Ok(Vec::new());
        }
        let bytes = bytes as u64;
        let staging = self.staging(bytes)?;
        self.gpu.submit("flow_heat_read", |encoder| {
            if let Some(step) = step {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("flow_heat_read"),
                    timestamp_writes: None,
                });
                self.dispatch(&mut pass, step);
            }
            encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes);
        })?;
        Ok(self.gpu.read(&staging, bytes)?)
    }
}

impl Heat for Gpu<'_> {
    fn exchanged(&mut self) -> Result<Vec<[f32; 4]>, FlowError> {
        let warm = self.heat()?;
        let finest = warm.blocks.len() - 1;
        let values = self.fetch(
            Some(&warm.given[self.parity(finest)]),
            &warm.given_values,
            16 * warm.tank.heat[finest].solids,
        )?;
        Ok(values.as_chunks::<4>().0.to_vec())
    }

    fn zone_air(&mut self) -> Result<Vec<Vec<Macro>>, FlowError> {
        let warm = self.heat()?;
        let count: usize = warm.tank.zones.iter().map(|zone| zone.cells.len()).sum();
        let values = self.fetch(warm.pick.as_ref(), &warm.picked, 16 * count)?;
        let mut cells = values.as_chunks::<4>().0.iter().copied();
        Ok(warm
            .tank
            .zones
            .iter()
            .map(|zone| cells.by_ref().take(zone.cells.len()).collect())
            .collect())
    }

    fn adjust(&mut self, shifts: &[f32], pushes: &[Push]) -> Result<(), FlowError> {
        let warm = self.heat()?;
        let finest = warm.blocks.len() - 1;
        let words = lifting(warm.tank.heat[finest].lift, pushes);
        let queue = &self.gpu.queue;
        queue.write_buffer(&warm.lifting, 0, bytemuck::cast_slice(&words));
        queue.write_buffer(&warm.shifts, 0, bytemuck::cast_slice(shifts));
        let shift = &warm.shift[self.parity(finest)];
        Ok(self.gpu.submit("flow_heat_shift", |encoder| {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("flow_heat_shift"),
                timestamp_writes: None,
            });
            self.dispatch(&mut pass, shift);
        })?)
    }

    fn warm_now(&mut self, level: usize) -> Result<Vec<f32>, FlowError> {
        let warm = self.heat()?;
        let own = &warm.tank.tank.levels[level];
        let buffer = &warm.blocks[level].t[self.parity(level)];
        let values = self.fetch(None, buffer, 4 * own.places.count())?;
        Ok(own_values(own, &values, 1.0))
    }

    fn warm_mean(&mut self, level: usize) -> Result<Vec<f32>, FlowError> {
        if self.averaged == 0 {
            return self.warm_now(level);
        }
        let warm = self.heat()?;
        let own = &warm.tank.tank.levels[level];
        let values = self.fetch(None, &warm.blocks[level].sums, 4 * own.places.count())?;
        Ok(own_values(own, &values, 1.0 / self.averaged as f32))
    }
}
