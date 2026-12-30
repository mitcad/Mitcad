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
/// The time a batch of steps aims at: the cancel flag is read after each,
/// and the devices read it within the batch too (mitcad#6426).
pub(crate) const AIM: Duration = Duration::from_millis(250);
/// How often a solve waiting for the GPU to open looks at its cancel flag.
#[cfg(feature = "gpu")]
const LOOK: Duration = Duration::from_millis(50);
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
/// Every stage reads the cancel flag at least every few tenths of a second
/// (mitcad#6426): laying the tunnel out, finding the bodies in the cells
/// and filling them, opening and filling the device, the steps (on the CPU
/// before each box's step, on the GPU between two submissions) and reading
/// the flow of a look while it develops. The last results are read on all
/// cores.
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
    let tank = tunnel.tank_until(&|| control.cancelled())?;
    if control.cancelled() {
        return Err(FlowError::Cancelled);
    }
    let (mut backend, gpu) = backend_of(&tank, control, compute)?;
    if control.cancelled() {
        return Err(FlowError::Cancelled);
    }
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
    control: &Control<'t>,
    compute: Compute,
) -> Result<(Box<dyn Backend + 't>, bool), FlowError> {
    let device = match compute {
        Compute::Cpu => None,
        Compute::Gpu if !control.gpu_allowed() => return Err(FlowError::NoGpu),
        Compute::Gpu => Some(opened(crate::gpu::any, control)?.ok_or(FlowError::NoGpu)?),
        Compute::Auto if control.gpu_allowed() && tank.cells() >= GPU_CELLS => {
            opened(crate::gpu::hardware, control)?
        }
        Compute::Auto => None,
    };
    if let Some(device) = device {
        match crate::gpu::Gpu::new_until(device, tank, control.flag()) {
            Ok(gpu) => return Ok((Box::new(gpu), true)),
            // Too many cells for the GPU's memory, known before the first
            // step: the computer's own holds more.
            Err(FlowError::TooLarge) if compute == Compute::Auto => crate::gpu::forget_stopped(),
            Err(error) => return Err(error),
        }
    }
    Ok((
        Box::new(Cpu::new_until(tank, control.threads(), control.flag())?),
        false,
    ))
}

/// The GPU `open` gives, opened on a thread of its own the first time: the
/// driver may take seconds to start and compile the kernels, and a solve
/// cancelled meanwhile ends at once (mitcad#6426). The device opened
/// anyway is kept for the next solve.
#[cfg(feature = "gpu")]
pub(crate) fn opened(
    open: fn() -> Option<std::sync::Arc<crate::gpu::Opened>>,
    control: &Control<'_>,
) -> Result<Option<std::sync::Arc<crate::gpu::Opened>>, FlowError> {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    // A test planned that no GPU opens for this solve.
    if mitcad_gpu::testing::fault_at(mitcad_gpu::testing::OPEN).is_some() {
        return Ok(None);
    }
    let (send, receive) = channel();
    let spawned = std::thread::Builder::new()
        .name("flow-gpu".to_owned())
        .spawn(move || {
            // The receiver may have stopped waiting: nothing to tell then.
            let _ = send.send(open());
        });
    if spawned.is_err() {
        return Ok(open());
    }
    loop {
        match receive.recv_timeout(LOOK) {
            Ok(device) => return Ok(device),
            Err(RecvTimeoutError::Timeout) if control.cancelled() => {
                return Err(FlowError::Cancelled);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
        }
    }
}

#[cfg(not(feature = "gpu"))]
fn backend_of<'t>(
    tank: &'t Tank,
    control: &Control<'t>,
    compute: Compute,
) -> Result<(Box<dyn Backend + 't>, bool), FlowError> {
    if compute == Compute::Gpu {
        return Err(FlowError::NoGpu);
    }
    Ok((
        Box::new(Cpu::new_until(tank, control.threads(), control.flag())?),
        false,
    ))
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
        if control.cancelled() {
            return Err(FlowError::Cancelled);
        }
        // Where a cancel leaves the solve: what there is once the air has
        // passed the bodies, nothing before, nor of a box left halfway
        // through its step (`whole`).
        let kept = reaching(KEPT);
        let stopped = |done: usize, whole: bool| {
            if done < kept || !whole {
                Err(FlowError::Cancelled)
            } else {
                Ok(Ended::Stopped)
            }
        };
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
            // A device that saw the cancel flag within the batch gives the
            // samples of its whole steps.
            let cut_short = match backend.run(steps, done >= settle, &mut samples) {
                Ok(()) => false,
                Err(FlowError::Cancelled) => true,
                Err(error) => return Err(error),
            };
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
            if cut_short {
                break stopped(done, backend.whole())?;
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
                break stopped(done, backend.whole())?;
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
                // A look a cancel came into is left (mitcad#6426).
                match self.results(backend, &track, &surface, Ended::Running, control) {
                    Ok(results) => live(results),
                    Err(FlowError::Cancelled) => break stopped(done, backend.whole())?,
                    Err(error) => return Err(error),
                }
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
        self.results(backend, &track, &surface, ended, control)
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

    /// The results so far. A look while the flow develops
    /// ([`Ended::Running`]) ends with [`FlowError::Cancelled`] when the
    /// cancel flag is set between two boxes; the last results are read to
    /// their end, on all cores.
    fn results(
        &self,
        backend: &mut dyn Backend,
        track: &Track,
        surface: &Surface,
        ended: Ended,
        control: &Control<'_>,
    ) -> Result<Results, FlowError> {
        let tank = self.tank;
        let mut boxes = Vec::with_capacity(tank.levels.len());
        for (k, level) in tank.levels.iter().enumerate() {
            if ended == Ended::Running && control.cancelled() {
                return Err(FlowError::Cancelled);
            }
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
