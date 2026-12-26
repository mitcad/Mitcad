// SPDX-License-Identifier: MIT
//! A solve from the problem to the results: lays the tunnel out, picks the
//! device, steps until the force settles, and gathers the flow.

use std::time::{Duration, Instant};

use crate::backend::Backend;
use crate::control::{Control, Progress, measured, speed};
use crate::cpu::Cpu;
use crate::error::FlowError;
use crate::field::{Field, FieldBox, MOST_CELLS, cells};
use crate::forces::{Reading, Track, Travel};
use crate::problem::{Problem, Tunnel};
use crate::results::{Ended, Results};
use crate::surface::Surface;
use crate::tank::Tank;

/// Where a solve runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compute {
    /// The GPU when the caller allows it, one is there, the cells fit in
    /// it and there are enough of them; the CPU otherwise.
    #[default]
    Auto,
    Cpu,
    /// The GPU whatever the size, an emulation too; refused without one.
    Gpu,
}

/// The fewest cells worth copying to the GPU.
#[cfg(feature = "gpu")]
pub(crate) const GPU_CELLS: usize = 200_000;
/// The travel before which a cancelled solve has nothing worth keeping: the
/// air has not yet passed the bodies' wake.
pub const KEPT: f64 = 5.0;
/// The time a batch of steps aims at: the cancel flag is read after each.
pub(crate) const AIM: Duration = Duration::from_millis(250);
/// The most readings of the force kept in the results.
const READINGS: usize = 4000;
/// The time to the first look at the flow while it develops: soon, so that
/// whoever solves sees that and how the air moves.
const FIRST_LIVE: Duration = Duration::from_secs(1);
/// The least time between two later looks.
const LIVE: Duration = Duration::from_secs(5);
/// A coefficient beyond this is a flow growing without bound.
const RUNAWAY: f64 = 1e4;
/// The memory taken when the computer does not say how much it has free.
pub const MEMORY: u64 = 8 << 30;

/// The time to the next look at the flow after one that took `cost`: at most
/// a tenth of the time goes to looking.
fn next_look(cost: Duration) -> Duration {
    LIVE.max(10 * cost)
}

/// What a solve will take, before it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub cells: usize,
    /// Bytes.
    pub memory: u64,
    /// The longest solve's seconds, from the last solve in this session on
    /// the same kind of device; none before one.
    pub seconds: Option<f64>,
    /// The device it would run on: `CPU` or the GPU's name.
    pub device: String,
}

/// What a solve of `tunnel` will take. Opens the GPU when it is allowed.
pub fn estimate(tunnel: &Tunnel, gpu_allowed: bool) -> Estimate {
    let gpu = if gpu_allowed { gpu_for(tunnel) } else { None };
    let updates = tunnel.updates() * Travel::default().slow / tunnel.travel();
    Estimate {
        cells: tunnel.cells(),
        memory: tunnel.memory(),
        seconds: speed(gpu.is_some(), false).map(|speed| updates / speed),
        device: gpu.unwrap_or_else(|| "CPU".to_owned()),
    }
}

/// The GPU a tunnel of this size is solved on.
#[cfg(feature = "gpu")]
fn gpu_for(tunnel: &Tunnel) -> Option<String> {
    if tunnel.cells() < GPU_CELLS {
        return None;
    }
    crate::gpu::hardware().map(|gpu| gpu.name.clone())
}

#[cfg(not(feature = "gpu"))]
fn gpu_for(_tunnel: &Tunnel) -> Option<String> {
    None
}

/// Solves the flow around the bodies until its force settles.
///
/// Cancelled, it gives what it has once the wind has travelled [`KEPT`]
/// lengths ([`Ended::Stopped`]), and [`FlowError::Cancelled`] before.
pub fn solve(problem: &Problem, control: &Control<'_>) -> Result<Results, FlowError> {
    solve_with(problem, control, &Travel::default(), Compute::Auto)
}

/// [`solve`] with its lengths and device chosen (the tests').
pub fn solve_with(
    problem: &Problem,
    control: &Control<'_>,
    plan: &Travel,
    compute: Compute,
) -> Result<Results, FlowError> {
    let started = Instant::now();
    let tunnel = Tunnel::new(problem)?;
    control.report(Progress {
        fraction: 0.0,
        travel: 0.0,
        seconds_left: None,
        drag: None,
        hottest: None,
    });
    let limit = control.memory().or_else(free_memory).unwrap_or(MEMORY);
    if tunnel.memory() > limit {
        return Err(FlowError::Memory {
            needed: tunnel.memory(),
            limit,
        });
    }
    if control.cancelled() {
        return Err(FlowError::Cancelled);
    }
    let tank = tunnel.tank()?;
    let (mut backend, gpu) = backend_of(&tank, control, compute)?;
    let run = Run {
        problem,
        tunnel: &tunnel,
        tank: &tank,
        plan,
        started,
    };
    run.steps(backend.as_mut(), gpu, control)
}

/// The device a solve runs on, and whether it is a GPU.
#[cfg(feature = "gpu")]
fn backend_of<'t>(
    tank: &'t Tank,
    control: &Control<'_>,
    compute: Compute,
) -> Result<(Box<dyn Backend + 't>, bool), FlowError> {
    let device = match compute {
        Compute::Cpu => None,
        Compute::Gpu if !control.gpu_allowed() => return Err(FlowError::NoGpu),
        Compute::Gpu => Some(crate::gpu::any().ok_or(FlowError::NoGpu)?),
        Compute::Auto if control.gpu_allowed() && tank.cells() >= GPU_CELLS => {
            crate::gpu::hardware()
        }
        Compute::Auto => None,
    };
    if let Some(device) = device {
        match crate::gpu::Gpu::new(device, tank) {
            Ok(gpu) => return Ok((Box::new(gpu), true)),
            // Too many cells for the GPU's memory, known before the first
            // step: the computer's own holds more.
            Err(FlowError::TooLarge) if compute == Compute::Auto => {}
            Err(error) => return Err(error),
        }
    }
    Ok((Box::new(Cpu::new(tank, control.threads())), false))
}

#[cfg(not(feature = "gpu"))]
fn backend_of<'t>(
    tank: &'t Tank,
    control: &Control<'_>,
    compute: Compute,
) -> Result<(Box<dyn Backend + 't>, bool), FlowError> {
    if compute == Compute::Gpu {
        return Err(FlowError::NoGpu);
    }
    Ok((Box::new(Cpu::new(tank, control.threads())), false))
}

/// The memory the computer has free ([`crate::memory`]); none where the
/// system does not say.
pub fn free_memory() -> Option<u64> {
    crate::memory::read().map(|memory| memory.available)
}

/// A solve under way.
struct Run<'a> {
    problem: &'a Problem,
    tunnel: &'a Tunnel,
    tank: &'a Tank,
    plan: &'a Travel,
    started: Instant,
}

impl Run<'_> {
    fn steps(
        &self,
        backend: &mut dyn Backend,
        gpu: bool,
        control: &Control<'_>,
    ) -> Result<Results, FlowError> {
        let numbers = &self.tunnel.numbers;
        let per_step = self.tunnel.travel();
        // The step after which the travel reaches a length.
        let reaching = |travel: f64| (travel / per_step).ceil().max(1.0) as usize;
        let settle = reaching(self.plan.settle);
        let most = reaching(self.plan.most).max(settle + 1);
        let slow = reaching(self.plan.slow).max(most);
        let window = reaching(self.plan.window);
        // The force in the finest cells over what the coefficient is on.
        let area = numbers.frontal_area / (numbers.cell_size * numbers.cell_size);
        let over = 2.0 / (self.tunnel.speed * self.tunnel.speed * area);

        let mut track = Track::default();
        let mut samples = Vec::new();
        let mut done = 0;
        let mut batch = 1usize;
        let stepping = Instant::now();
        let mut looked = Instant::now();
        let mut look_after = FIRST_LIVE;
        let surface = Surface::of(&self.tunnel.bodies, numbers.cell_size);
        let ended = loop {
            // A batch ends where the mean begins, at a window's end and at
            // the last step.
            let end = if done < most { most } else { slow };
            let next = if done < settle {
                settle
            } else {
                (settle + ((done - settle) / window + 1) * window).min(end)
            };
            let steps = batch.min(next - done);
            if done == settle {
                backend.restart_mean()?;
            }
            let began = Instant::now();
            samples.clear();
            backend.run(steps, done >= settle, &mut samples)?;
            for sample in &samples {
                done += 1;
                track.readings.push(Reading {
                    travel: done as f64 * per_step,
                    force: sample.force.map(|f| f * over),
                    torque: sample.torque.map(|t| t * over / numbers.cells_across),
                });
            }
            let took = began.elapsed();
            if took < AIM / 2 && steps == batch {
                batch = (2 * batch).min(1024);
            } else if took > 2 * AIM {
                batch = (batch / 2).max(1);
            }
            let latest = track.readings.last().map_or([0.0; 3], |r| r.force);
            if latest.iter().any(|v| !v.is_finite() || v.abs() > RUNAWAY) {
                return Err(FlowError::Unstable);
            }
            let stepped = stepping.elapsed().as_secs_f64();
            control.report(Progress {
                fraction: done as f64 / slow as f64,
                travel: done as f64 * per_step,
                seconds_left: (stepped > 1.0).then(|| stepped * (slow - done) as f64 / done as f64),
                drag: Some(self.drag(&track)),
                hottest: None,
            });
            if control.cancelled() {
                if done < reaching(KEPT) {
                    return Err(FlowError::Cancelled);
                }
                break Ended::Stopped;
            }
            // The last window may end with the last step before it is full.
            let at_end = done > settle
                && ((done - settle).is_multiple_of(window) || done == most || done >= slow);
            if at_end && track.settled(self.plan) {
                break Ended::Settled;
            }
            // Past the usual end only for a slow or a growing swing.
            if done >= slow || (at_end && done >= most && !track.swings_on(self.plan)) {
                break Ended::Longest;
            }
            if let Some(live) = control.live()
                && looked.elapsed() > look_after
            {
                let began = Instant::now();
                live(self.results(backend, &track, &surface, Ended::Running)?);
                look_after = next_look(began.elapsed());
                looked = Instant::now();
            }
        };
        let stepped = stepping.elapsed().as_secs_f64();
        measured(
            gpu,
            false,
            self.tank.updates() * done as f64 / stepped.max(1e-3),
        );
        self.results(backend, &track, &surface, ended)
    }

    /// The drag of the readings so far (N): of the last window's worth.
    fn drag(&self, track: &Track) -> f64 {
        let last = track.readings.last().map_or(0.0, |r| r.travel);
        let from = track
            .readings
            .partition_point(|r| r.travel < last - self.plan.window.min(0.5 * last));
        let recent = &track.readings[from..];
        let mean = recent.iter().map(|r| r.force[0]).sum::<f64>() / recent.len().max(1) as f64;
        let problem = self.problem;
        let pressure = 0.5 * problem.fluid.density * problem.speed * problem.speed;
        mean * pressure * self.tunnel.numbers.frontal_area * 1e-6
    }

    fn results(
        &self,
        backend: &mut dyn Backend,
        track: &Track,
        surface: &Surface,
        ended: Ended,
    ) -> Result<Results, FlowError> {
        let tank = self.tank;
        let mut boxes = Vec::with_capacity(tank.levels.len());
        for (k, level) in tank.levels.iter().enumerate() {
            let grid = level.grid(tank.origin);
            // The finer box in this one's cells.
            let inner = tank.levels.get(k + 1).map(|inner| {
                let from = [0, 1, 2].map(|d| inner.low[d] / 2 - level.low[d]);
                let own = inner.places.cells.map(|c| (c - 2 * inner.margin) / 2);
                (from, [0, 1, 2].map(|d| from[d] + own[d]))
            });
            let covered = |here: [usize; 3]| {
                inner
                    .is_some_and(|(from, to)| (0..3).all(|d| here[d] >= from[d] && here[d] < to[d]))
            };
            let speed = self.tunnel.speed;
            let now = backend.now(k)?;
            if now.iter().flatten().any(|v| !v.is_finite()) {
                return Err(FlowError::Unstable);
            }
            let last = cells(level, covered, &now, speed);
            drop(now);
            let mean = cells(level, covered, &backend.mean(k)?, speed);
            boxes.push(FieldBox { grid, mean, last });
        }
        let mut field = Field { boxes };
        field.thin(MOST_CELLS);
        let every = track.readings.len().div_ceil(READINGS).max(1);
        Ok(Results {
            frame: self.tunnel.frame,
            numbers: self.tunnel.numbers,
            low: self.tunnel.low,
            high: self.tunnel.high,
            speed: self.problem.speed,
            fluid: self.problem.fluid,
            ground: self.problem.ground,
            device: backend.device(),
            seconds: self.started.elapsed().as_secs_f64(),
            travel: track.readings.last().map_or(0.0, |r| r.travel),
            ended,
            summary: track.summary(self.plan),
            track: Track {
                readings: track
                    .readings
                    .iter()
                    .skip(every - 1)
                    .step_by(every)
                    .copied()
                    .collect(),
            },
            field,
            surface: surface.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_look_comes_soon_and_the_later_ones_take_a_tenth_of_the_time() {
        const { assert!(FIRST_LIVE.as_millis() < LIVE.as_millis()) };
        assert_eq!(next_look(Duration::ZERO), LIVE);
        assert_eq!(next_look(Duration::from_millis(500)), LIVE);
        assert_eq!(next_look(Duration::from_secs(2)), Duration::from_secs(20));
    }
}
