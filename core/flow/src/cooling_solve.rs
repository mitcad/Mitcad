// SPDX-License-Identifier: MIT
//! A cooling solve from the problem to its results (mitcad#6431): lays the room
//! out, picks the device, steps until the temperatures settle.
//!
//! - After every tenth of a length the bodies are moved to where their heat is
//!   in balance ([`WarmTank::shifts`]), and each fan's pressure to its curve's at
//!   the flow it has.
//! - The temperatures are judged over windows of four lengths: a solve ends when
//!   the last two changes are under 0.5 % of the warmth, what is still to come by
//!   the changes' own decay under 1 %, and the bodies give what is made in them
//!   within 1 %.
//! - Air that turns out faster than the steps are for is stepped again from the
//!   start with shorter ones.

use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::backend::Heat;
use crate::control::{Control, Progress, measured, speed};
use crate::cooling::{BodyHeat, CoolingProblem, Room};
use crate::cooling_results::{
    BodyResult, CoolingResults, FaceResult, HeatReading, OpeningResult, counted, halved,
};
use crate::cpu::Cpu;
use crate::error::FlowError;
use crate::field::{Field, FieldBox, MOST_CELLS, cells};
use crate::forces::{Summary, Track};
use crate::heat::{Balance, Push, WarmTank};
use crate::heat_cpu::fastest;
use crate::openings::{OpeningKind, fan_pressure, vent_loss};
use crate::problem::Numbers;
use crate::results::{Ended, Results};
use crate::sight::Skin;
#[cfg(feature = "gpu")]
use crate::solve::opened;
use crate::solve::{AIM, Compute, Estimate, MEMORY, free_memory};
use crate::surface::Surface;

/// How long a solve goes on, in lengths of the bodies travelled at the speed its
/// steps are for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warming {
    /// Not judged before this.
    pub settle: f64,
    pub window: f64,
    pub most: f64,
    /// Between two balances of the bodies.
    pub every: f64,
}

impl Default for Warming {
    fn default() -> Self {
        Self {
            settle: 8.0,
            window: 4.0,
            most: 160.0,
            every: 0.1,
        }
    }
}

/// The last two changes of the warmth that end a solve, what may still come, and
/// how far the heat given may be off the heat made.
const CHANGE: f64 = 0.005;
const TO_COME: f64 = 0.01;
const BALANCE: f64 = 0.01;
/// Air this fast, in cells per step, needs shorter steps, for which it is to be
/// this fast.
const TOO_FAST: f32 = 0.15;
const WANTED: f64 = 0.08;
/// The most times a solve begins again.
const TRIES: usize = 4;
/// A cancelled solve has nothing worth keeping before this many lengths.
pub const KEPT: f64 = 8.0;
/// The share of the way to its curve a fan's pressure takes at each balance.
const FOLLOWS: f64 = 0.2;
/// The most readings kept.
const READINGS: usize = 2000;
/// Kelvins no solve that goes well reaches.
const RUNAWAY: f64 = 20_000.0;

/// What a solve of the room will take, at most. Opens the GPU when it is
/// allowed.
pub fn estimate_cooling(room: &Room, gpu_allowed: bool) -> Estimate {
    let gpu = if gpu_allowed { gpu_for(room) } else { None };
    let updates = room.updates() * Warming::default().most / room.travel();
    Estimate {
        cells: room.cells(),
        memory: room.memory(),
        seconds: speed(gpu.is_some(), true).map(|speed| updates / speed),
        device: gpu.unwrap_or_else(|| "CPU".to_owned()),
    }
}

#[cfg(feature = "gpu")]
fn gpu_for(room: &Room) -> Option<String> {
    if room.cells() < crate::solve::GPU_CELLS {
        return None;
    }
    crate::gpu::warm_hardware().map(|gpu| gpu.name.clone())
}

#[cfg(not(feature = "gpu"))]
fn gpu_for(_room: &Room) -> Option<String> {
    None
}

/// Solves the temperatures of the bodies and of the air around them until they
/// settle.
///
/// Cancelled, it gives what it has once [`KEPT`] lengths are travelled
/// ([`Ended::Stopped`]), and [`FlowError::Cancelled`] before. Every stage looks
/// at the cancel flag: laying the cells out ([`Room::warm_tank_until`]), opening
/// the device and filling its first state, and the steps, on the CPU before each
/// box's and on the GPU between two submissions (mitcad#7126).
pub fn solve_cooling(
    problem: &CoolingProblem,
    control: &Control<'_>,
) -> Result<CoolingResults, FlowError> {
    solve_cooling_with(problem, control, &Warming::default(), Compute::Auto)
}

/// [`solve_cooling`] with its lengths and device chosen (the tests').
pub fn solve_cooling_with(
    problem: &CoolingProblem,
    control: &Control<'_>,
    plan: &Warming,
    compute: Compute,
) -> Result<CoolingResults, FlowError> {
    let started = Instant::now();
    let mut slower = 1.0;
    for _ in 0..TRIES {
        let room = Room::new(problem, slower)?;
        control.report(Progress {
            fraction: 0.0,
            travel: 0.0,
            seconds_left: None,
            drag: None,
            hottest: None,
        });
        let limit = control.memory().or_else(free_memory).unwrap_or(MEMORY);
        if room.memory() > limit {
            return Err(FlowError::Memory {
                needed: room.memory(),
                limit,
            });
        }
        if control.cancelled() {
            return Err(FlowError::Cancelled);
        }
        let threads = match control.threads() {
            0 => std::thread::available_parallelism().map_or(1, usize::from),
            threads => threads,
        };
        let flag = control.flag();
        let stop = || flag.is_some_and(|flag| flag.load(Ordering::Relaxed));
        let (tank, skin) = room.tank(threads, &stop)?;
        if control.cancelled() {
            return Err(FlowError::Cancelled);
        }
        let (mut backend, gpu) = backend_of(&tank, control, compute)?;
        let run = Run {
            problem,
            room: &room,
            tank: &tank,
            skin: &skin,
            plan,
            started,
        };
        match run.steps(backend.as_mut(), gpu, control)? {
            Outcome::Done(results) => return Ok(*results),
            Outcome::TooFast(times) => slower *= times,
        }
    }
    Err(FlowError::Unstable)
}

/// The device a solve runs on, and whether it is a GPU.
#[cfg(feature = "gpu")]
fn backend_of<'t>(
    tank: &'t WarmTank,
    control: &Control<'t>,
    compute: Compute,
) -> Result<(Box<dyn Heat + 't>, bool), FlowError> {
    let device = match compute {
        Compute::Cpu => None,
        Compute::Gpu if !control.gpu_allowed() => return Err(FlowError::NoGpu),
        Compute::Gpu => Some(opened(crate::gpu::warm_any, control)?.ok_or(FlowError::NoGpu)?),
        Compute::Auto if control.gpu_allowed() && tank.tank.cells() >= crate::solve::GPU_CELLS => {
            opened(crate::gpu::warm_hardware, control)?
        }
        Compute::Auto => None,
    };
    if let Some(device) = device {
        match crate::gpu::Gpu::warm_until(device, tank, control.flag()) {
            Ok(gpu) => return Ok((Box::new(gpu), true)),
            // Too many cells for the GPU's memory: the computer's own holds
            // more.
            Err(FlowError::TooLarge) if compute == Compute::Auto => crate::gpu::forget_stopped(),
            Err(error) => return Err(error),
        }
    }
    Ok((
        Box::new(Cpu::warm_until(tank, control.threads(), control.flag())?),
        false,
    ))
}

#[cfg(not(feature = "gpu"))]
fn backend_of<'t>(
    tank: &'t WarmTank,
    control: &Control<'t>,
    compute: Compute,
) -> Result<(Box<dyn Heat + 't>, bool), FlowError> {
    if compute == Compute::Gpu {
        return Err(FlowError::NoGpu);
    }
    Ok((
        Box::new(Cpu::warm_until(tank, control.threads(), control.flag())?),
        false,
    ))
}

enum Outcome {
    Done(Box<CoolingResults>),
    /// The air is this many times too fast for the steps.
    TooFast(f64),
}

/// The means of a window.
#[derive(Clone, Debug, Default)]
struct Window {
    count: usize,
    /// What the bodies' cells gave ([`Heat::exchanged`]).
    cells: Vec<[f64; 4]>,
    /// Each body's balance, summed.
    bodies: Vec<Balance>,
    flows: Vec<f64>,
    pressures: Vec<f64>,
}

impl Window {
    fn add(&mut self, cells: &[[f32; 4]], bodies: &[Balance], flows: &[f64], pressures: &[f64]) {
        if self.count == 0 {
            self.cells = vec![[0.0; 4]; cells.len()];
            self.bodies = vec![Balance::default(); bodies.len()];
            self.flows = vec![0.0; flows.len()];
            self.pressures = vec![0.0; pressures.len()];
        }
        self.count += 1;
        for (sum, value) in self.cells.iter_mut().flatten().zip(cells.iter().flatten()) {
            *sum += f64::from(*value);
        }
        for (sum, body) in self.bodies.iter_mut().zip(bodies) {
            sum.source += body.source;
            sum.air += body.air;
            sum.radiated += body.radiated;
            sum.touch += body.touch;
            sum.mean += body.mean;
            sum.highest += body.highest;
        }
        for (sum, value) in self.flows.iter_mut().zip(flows) {
            *sum += value;
        }
        for (sum, value) in self.pressures.iter_mut().zip(pressures) {
            *sum += value;
        }
    }

    fn over(&self) -> f64 {
        1.0 / self.count.max(1) as f64
    }

    /// The heat given over the heat made, less 1.
    fn balance(&self) -> f64 {
        let made: f64 = self.bodies.iter().map(|b| b.source).sum();
        let given: f64 = self.bodies.iter().map(|b| b.air + b.radiated).sum();
        let size: f64 = self.bodies.iter().map(|b| b.source.abs()).sum();
        if size > 0.0 {
            (given - made) / size
        } else {
            0.0
        }
    }

    /// What must hold still: each body's warmth, and what a held one takes, both
    /// over the largest there is.
    fn signals(&self, held: &[bool]) -> Vec<f64> {
        let largest = |values: &mut dyn Iterator<Item = f64>| {
            values.fold(0.0f64, |m, v| m.max(v.abs())).max(1e-300)
        };
        let warm = largest(&mut self.bodies.iter().map(|b| b.mean));
        let heat = largest(&mut self.bodies.iter().map(|b| b.source));
        self.bodies
            .iter()
            .zip(held)
            .map(|(b, held)| {
                if *held {
                    b.source / heat
                } else {
                    b.mean / warm
                }
            })
            .collect()
    }
}

/// The largest change from one window's signals to the next's.
fn change(before: &[f64], after: &[f64]) -> f64 {
    before
        .iter()
        .zip(after)
        .fold(0.0, |m, (a, b)| m.max((a - b).abs()))
}

/// Whether changes that go on as they did (`first`, then `second`) are over: the
/// rest of their geometric series is small. Both have to be small: a warmth that
/// swings hardly changes at its turning points.
fn settled(first: f64, second: f64) -> bool {
    if first.max(second) > CHANGE {
        return false;
    }
    let share = if first > 0.0 { second / first } else { 0.0 };
    // Under a tenth of what is asked the changes are the flow's own flutter,
    // which does not decay.
    second < 0.1 * CHANGE || (share < 1.0 && second * share / (1.0 - share) < TO_COME)
}

/// A solve under way.
struct Run<'a> {
    problem: &'a CoolingProblem,
    room: &'a Room,
    tank: &'a WarmTank,
    skin: &'a Skin,
    plan: &'a Warming,
    started: Instant,
}

/// The fans' and vents' part of a solve.
struct Winds {
    pressures: Vec<f64>,
    flows: Vec<f64>,
    pushes: Vec<Push>,
}

impl Run<'_> {
    /// The volume flow of one of the solver's (m³/s).
    fn cubic_metres(&self) -> f64 {
        let h = self.room.numbers.cell_size * 1e-3;
        h * h * h / self.room.step
    }

    /// What the fans and vents do at the flows they have. A fan's pressure goes
    /// a share of the way to its curve's.
    fn winds(&self, winds: &mut Winds, air: &[Vec<[f32; 4]>]) {
        let h = self.room.numbers.cell_size * 1e-3;
        let density = self.room.air.air.density;
        let steps = self.room.step * self.room.step / h;
        for (k, (zone, opening)) in self
            .tank
            .zones
            .iter()
            .zip(&self.problem.openings)
            .enumerate()
        {
            let out: f64 = air
                .get(k)
                .into_iter()
                .flatten()
                .map(|v| (0..3).map(|d| f64::from(v[d]) * zone.along[d]).sum::<f64>())
                .sum::<f64>()
                / zone.layers
                * self.cubic_metres();
            match &opening.kind {
                OpeningKind::Vent { open } => {
                    let loss = vent_loss(*open);
                    winds.pushes[k].resistance = (0.5 * loss / zone.layers) as f32;
                    let area = self.room.places[k].area * 1e-6;
                    winds.flows[k] = out;
                    winds.pressures[k] = 0.5 * density * loss * (out / area).powi(2);
                }
                OpeningKind::Fan { curve, inward } => {
                    let way = if *inward { -1.0 } else { 1.0 };
                    let wanted = fan_pressure(curve, way * out);
                    winds.pressures[k] += FOLLOWS * (wanted - winds.pressures[k]);
                    winds.flows[k] = way * out;
                    let push = way * winds.pressures[k] / (density * zone.layers * h) * steps;
                    winds.pushes[k].along = zone.along.map(|v| (v * push) as f32);
                }
            }
        }
    }

    fn steps(
        &self,
        backend: &mut dyn Heat,
        gpu: bool,
        control: &Control<'_>,
    ) -> Result<Outcome, FlowError> {
        let per_step = self.room.travel();
        let reaching = |travel: f64| (travel / per_step).ceil().max(1.0) as usize;
        let every = reaching(self.plan.every);
        // Whole balances fill the parts of a solve.
        let whole = |travel: f64| reaching(travel).div_ceil(every) * every;
        let settle = whole(self.plan.settle);
        let window = whole(self.plan.window);
        let most = settle + (reaching(self.plan.most).div_ceil(window)).max(3) * window;
        let held: Vec<bool> = self
            .problem
            .bodies
            .iter()
            .map(|b| matches!(b.heat, BodyHeat::Held(_)))
            .collect();
        let watts = self.room.watts();
        let zones = self.tank.zones.len();
        let mut winds = Winds {
            pressures: vec![0.0; zones],
            flows: vec![0.0; zones],
            pushes: vec![Push::default(); zones],
        };
        self.winds(&mut winds, &[]);
        backend.adjust(&vec![0.0; held.len()], &winds.pushes)?;

        let mut history = Vec::new();
        let mut samples = Vec::new();
        let mut now = Window::default();
        let mut last: Option<(Window, Vec<f64>)> = None;
        let mut changes: Vec<f64> = Vec::new();
        let mut done = 0;
        let mut batch = every;
        let stepping = Instant::now();
        let ended = 'solve: loop {
            if done >= settle && (done - settle).is_multiple_of(window) {
                backend.restart_mean()?;
            }
            // One balance's steps, in batches short enough to be stopped.
            let mut left = every;
            while left > 0 {
                let steps = batch.min(left);
                let began = Instant::now();
                samples.clear();
                // A device that saw the cancel flag within the batch gives the
                // samples of its whole steps (mitcad#7126).
                let cut_short = match backend.run(steps, done >= settle, &mut samples) {
                    Ok(()) => false,
                    Err(FlowError::Cancelled) => true,
                    Err(error) => return Err(error),
                };
                if cut_short {
                    done += samples.len();
                    if done < reaching(KEPT) || !backend.whole() {
                        return Err(FlowError::Cancelled);
                    }
                    // What the last balance found is told.
                    break 'solve Ended::Stopped;
                }
                if began.elapsed() > 2 * AIM {
                    batch = (steps / 2).max(1);
                }
                done += steps;
                left -= steps;
                if control.cancelled() && done < reaching(KEPT) {
                    return Err(FlowError::Cancelled);
                }
            }
            let given = backend.exchanged()?;
            let bodies = self.tank.balances(&given);
            let hottest = bodies
                .iter()
                .fold(f64::NEG_INFINITY, |m, b| m.max(b.highest));
            let bad = |v: f64| !v.is_finite() || v.abs() > RUNAWAY;
            if bodies.iter().any(|b| bad(b.mean) || !b.air.is_finite())
                || samples
                    .iter()
                    .any(|s| s.force.iter().any(|v| !v.is_finite()))
            {
                return Err(FlowError::Unstable);
            }
            let air = backend.zone_air()?;
            self.winds(&mut winds, &air);
            backend.adjust(&self.tank.shifts(&bodies), &winds.pushes)?;
            // Before the first window only the last reading counts.
            if done <= settle + every {
                now = Window::default();
            }
            now.add(&given, &bodies, &winds.flows, &winds.pressures);
            history.push(HeatReading {
                travel: done as f64 * per_step,
                highest: self.problem.ambient + hottest,
                air: watts * bodies.iter().map(|b| b.air).sum::<f64>(),
                radiated: watts * bodies.iter().map(|b| b.radiated).sum::<f64>(),
            });
            let stepped = stepping.elapsed().as_secs_f64();
            control.report(Progress {
                fraction: (done as f64 / most as f64).min(1.0),
                travel: done as f64 * per_step,
                seconds_left: (stepped > 1.0)
                    .then(|| stepped * most.saturating_sub(done) as f64 / done as f64),
                drag: None,
                hottest: Some(self.problem.ambient + hottest),
            });
            if control.cancelled() {
                if done < reaching(KEPT) {
                    return Err(FlowError::Cancelled);
                }
                break Ended::Stopped;
            }
            if done < settle || !(done - settle).is_multiple_of(window) {
                continue;
            }
            match self.too_fast(backend, control) {
                Ok(None) => {}
                Ok(Some(times)) => return Ok(Outcome::TooFast(times)),
                // A cancel that came while the flow was read.
                Err(FlowError::Cancelled) if done >= reaching(KEPT) => break Ended::Stopped,
                Err(error) => return Err(error),
            }
            if done == settle {
                continue;
            }
            let signals = now.signals(&held);
            if let Some((_, before)) = &last {
                changes.push(change(before, &signals));
            }
            let steady = match changes[..] {
                [.., first, second] => settled(first, second) && now.balance().abs() < BALANCE,
                _ => false,
            };
            last = Some((std::mem::take(&mut now), signals));
            if steady {
                break Ended::Settled;
            }
            if done >= most {
                break Ended::Longest;
            }
        };
        let stepped = stepping.elapsed().as_secs_f64();
        measured(
            gpu,
            true,
            self.tank.tank.updates() * done as f64 / stepped.max(1e-3),
        );
        // A solve stopped inside a window tells of what it has of it.
        let told = match last {
            Some((window, _)) if now.count == 0 || ended != Ended::Stopped => window,
            _ => now,
        };
        let results = self.results(backend, &told, changes.last().copied(), history, ended)?;
        Ok(Outcome::Done(Box::new(results)))
    }

    /// How many times too fast the air is for the steps; none when it is not.
    /// [`FlowError::Cancelled`] when the cancel flag is set before a box is read
    /// (mitcad#7126).
    fn too_fast(
        &self,
        backend: &mut dyn Heat,
        control: &Control<'_>,
    ) -> Result<Option<f64>, FlowError> {
        let mut most = 0.0f32;
        for (index, level) in self.tank.tank.levels.iter().enumerate() {
            if control.cancelled() {
                return Err(FlowError::Cancelled);
            }
            let now = backend.now(index)?;
            if now.iter().flatten().any(|v| !v.is_finite()) {
                return Err(FlowError::Unstable);
            }
            most = most.max(fastest(level, &now));
        }
        Ok((most > TOO_FAST).then(|| f64::from(most) / WANTED))
    }

    fn results(
        &self,
        backend: &mut dyn Heat,
        window: &Window,
        change: Option<f64>,
        history: Vec<HeatReading>,
        ended: Ended,
    ) -> Result<CoolingResults, FlowError> {
        let room = self.room;
        let numbers = room.numbers;
        let watts = room.watts();
        let over = window.over();
        let ambient = self.problem.ambient;
        let bodies: Vec<BodyResult> = window
            .bodies
            .iter()
            .zip(&self.problem.bodies)
            .map(|(b, body)| BodyResult {
                heat: body.heat,
                mean: ambient + over * b.mean,
                highest: ambient + over * b.highest,
                power: watts * over * b.source,
                air: watts * over * b.air,
                radiated: watts * over * b.radiated,
                touching: watts * over * b.touch,
            })
            .collect();
        let faces = self.faces(window, &bodies);
        let openings = self
            .problem
            .openings
            .iter()
            .zip(window.flows.iter().zip(&window.pressures))
            .map(|(opening, (flow, pressure))| OpeningResult {
                fan: matches!(opening.kind, OpeningKind::Fan { .. }),
                flow: over * flow,
                pressure: over * pressure,
            })
            .collect();

        let tank = &self.tank.tank;
        let mut boxes = Vec::with_capacity(tank.levels.len());
        let mut warmth = Vec::with_capacity(tank.levels.len());
        for (k, level) in tank.levels.iter().enumerate() {
            let inner = tank.levels.get(k + 1).map(|inner| {
                let from = [0, 1, 2].map(|d| inner.low[d] / 2 - level.low[d]);
                let own = inner.places.cells.map(|c| (c - 2 * inner.margin) / 2);
                (from, [0, 1, 2].map(|d| from[d] + own[d]))
            });
            let covered = |here: [usize; 3]| {
                inner
                    .is_some_and(|(from, to)| (0..3).all(|d| here[d] >= from[d] && here[d] < to[d]))
            };
            let last = cells(level, covered, &backend.now(k)?, room.speed);
            let mean = cells(level, covered, &backend.mean(k)?, room.speed);
            let warm = backend.warm_mean(k)?;
            if warm.iter().any(|v| !v.is_finite()) {
                return Err(FlowError::Unstable);
            }
            warmth.push(warm);
            boxes.push(FieldBox {
                grid: level.grid(tank.origin),
                mean,
                last,
            });
        }
        let surface = Surface::of(&room.bodies, numbers.cell_size).into_stored();
        let finest = &boxes[boxes.len() - 1];
        let skin_warmth = self.skin(&surface, finest, &warmth[warmth.len() - 1]);
        let mut field = Field { boxes };
        if field.cells() > MOST_CELLS {
            let at = field.boxes.len() - 1;
            warmth[at] = halved(&field.boxes[at].grid, &warmth[at]);
        }
        field.thin(MOST_CELLS);
        let (warmth, count) = counted(&warmth);
        let hottest = bodies
            .iter()
            .fold(0.0f64, |m, b| m.max((b.highest - ambient).abs()));
        let every = history.len().div_ceil(READINGS).max(1);
        let air = room.air.air;
        let wind = self.problem.wind.map_or(0.0, |(_, speed)| speed);
        let length = numbers.length * 1e-3;
        Ok(CoolingResults {
            flow: Results {
                frame: room.frame,
                numbers: Numbers {
                    length: numbers.length,
                    frontal_area: 0.0,
                    reynolds: air.density * wind * length / air.viscosity,
                    mach: wind / air.sound,
                    cells_across: numbers.cells_across,
                    cell_size: numbers.cell_size,
                    checked: false,
                    thin: numbers.thin,
                },
                low: room.low,
                high: room.high,
                speed: numbers.speed,
                fluid: air,
                ground: None,
                device: backend.device(),
                seconds: self.started.elapsed().as_secs_f64(),
                travel: history.last().map_or(0.0, |r| r.travel),
                ended,
                track: Track::default(),
                summary: Summary::default(),
                field,
                surface,
            },
            numbers,
            ambient,
            windy: room.windy(),
            rayleigh: room.rayleigh(hottest),
            bodies,
            faces,
            openings,
            history: history.into_iter().skip(every - 1).step_by(every).collect(),
            balance: window.balance(),
            change,
            warmth,
            count,
            surface: skin_warmth,
        })
    }

    /// The heat of each face: each of the bodies' cells' shared over the pieces of
    /// face on it by their area. What cells without a piece give (at an edge the
    /// steps make) goes to the body's faces by theirs, so that they add up to the
    /// body's.
    fn faces(&self, window: &Window, bodies: &[BodyResult]) -> Vec<FaceResult> {
        let watts = self.room.watts();
        let over = window.over();
        let mut on = vec![0.0f64; window.cells.len()];
        for piece in &self.skin.pieces {
            on[piece.record as usize] += piece.area;
        }
        let owners = self.room.face_bodies();
        let mut sums = vec![[0.0f64; 3]; owners.len()];
        for piece in &self.skin.pieces {
            let record = piece.record as usize;
            let share = piece.area / on[record];
            let [air, radiated, _, warm] = window.cells[record];
            let sum = &mut sums[piece.face as usize];
            sum[0] += over * watts * air * share;
            sum[1] += over * watts * radiated * share;
            sum[2] += over * warm * piece.area;
        }
        let mut placed = vec![(0.0f64, 0.0f64, 0.0f64); bodies.len()];
        for ((sum, area), body) in sums.iter().zip(&self.skin.faces).zip(owners) {
            let of = &mut placed[*body as usize];
            of.0 += sum[0];
            of.1 += sum[1];
            of.2 += area;
        }
        let mut numbers = vec![0u32; bodies.len()];
        let mut out = Vec::with_capacity(sums.len());
        for ((sum, area), owner) in sums.iter().zip(&self.skin.faces).zip(owners) {
            let body = *owner as usize;
            let face = numbers[body];
            numbers[body] += 1;
            if *area <= 0.0 {
                continue;
            }
            let share = area / placed[body].2;
            out.push(FaceResult {
                body: *owner,
                face,
                area: *area,
                mean: self.problem.ambient + sum[2] / area,
                air: sum[0] + share * (bodies[body].air - placed[body].0),
                radiated: sum[1] + share * (bodies[body].radiated - placed[body].1),
            });
        }
        out
    }

    /// The bodies' warmth at the points of their surface: of the body's cell under
    /// each, or of the air there where the body is thinner than the cells.
    fn skin(&self, surface: &Surface, finest: &FieldBox, warmth: &[f32]) -> Vec<f32> {
        let grid = &finest.grid;
        let level = &self.tank.tank.levels[self.tank.tank.levels.len() - 1];
        let mut owners = vec![0u32; surface.points.len()];
        for (t, body) in surface.triangles.iter().zip(&surface.bodies) {
            for i in t {
                owners[*i as usize] = body + 1;
            }
        }
        let cell_of = |p: [f64; 3]| -> Option<[usize; 3]> {
            let at = [0, 1, 2].map(|d| (p[d] - grid.origin[d]) / grid.size);
            (0..3)
                .all(|d| at[d] >= 0.0 && at[d] < grid.cells[d] as f64)
                .then(|| at.map(|v| v as usize))
        };
        surface
            .points
            .iter()
            .zip(&surface.normals)
            .zip(&owners)
            .map(|((p, n), owner)| {
                let deep = [0.5, 0.25, 0.75, 0.0].iter().find_map(|deep| {
                    let at = [0, 1, 2].map(|d| p[d] - deep * grid.size * n[d]);
                    let cell = cell_of(at)?;
                    (self.tank.shape.owners[level.place(cell)] == *owner).then_some(cell)
                });
                deep.or_else(|| cell_of(*p))
                    .map_or(0.0, |cell| warmth[grid.cell_index(cell)])
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cooling::CooledBody;
    use crate::cpu::Tear;
    use crate::heat_cpu::Warmth;
    use crate::problem::Detail;
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::time::Duration;

    /// A cube of 40 mm heated in still air, on few cells.
    fn cube() -> CoolingProblem {
        let corner = |k: usize| [0, 1, 2].map(|d| if k >> d & 1 == 1 { 40.0 } else { 0.0 });
        let sides = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let surface: Vec<_> = sides
            .iter()
            .map(|side| side.map(corner))
            .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect();
        CoolingProblem {
            bodies: vec![CooledBody {
                faces: (0..surface.len() as u32).map(|t| t / 2).collect(),
                surface,
                conductivity: 200.0,
                emissivity: 0.2,
                heat: BodyHeat::Power(5.0),
            }],
            openings: Vec::new(),
            ambient: 25.0,
            height: 0.0,
            wind: None,
            down: [0.0, 0.0, -1.0],
            detail: Detail::Cell(4.9),
        }
    }

    /// The solve's own way to its device ends at a cancel, and so does each part
    /// of the heat's first state (mitcad#7126).
    #[test]
    fn a_cooling_cancelled_while_its_first_state_is_filled_ends_there() {
        let room = Room::new(&cube(), 1.0).expect("a room");
        let tank = room.warm_tank().expect("a tank");
        let set = AtomicBool::new(true);
        let control = Control::none().with_cancel(&set);
        let filled = backend_of(&tank, &control, Compute::Cpu).map(|_| ());
        assert_eq!(filled, Err(FlowError::Cancelled));

        let flow = Cpu::new(&tank.tank, 1);
        // Filled until its look number `after`; how often it looked.
        let filled = |after: usize| {
            let looks = AtomicUsize::new(0);
            let stopped = || looks.fetch_add(1, Ordering::Relaxed) >= after;
            let made = Warmth::new(&tank, &flow, &stopped).map(|_| ());
            (made, looks.load(Ordering::Relaxed))
        };
        let (made, total) = filled(usize::MAX);
        assert_eq!(made, Ok(()));
        let planes: usize = tank.tank.levels.iter().map(|l| l.places.cells[2]).sum();
        assert_eq!(total, tank.heat.len() + planes);
        for after in (0..total).step_by((total / 12).max(1)).chain([total - 1]) {
            assert_eq!(filled(after), (Err(FlowError::Cancelled), after + 1));
        }
    }

    /// Reading how fast the air is ends at a cancel, and so does a step of a
    /// box's heat once it has run for the time a step may (mitcad#7126).
    #[test]
    fn reading_the_flow_and_a_long_heat_step_end_at_a_cancel() {
        let problem = cube();
        let room = Room::new(&problem, 1.0).expect("a room");
        let (tank, skin) = room.tank(1, &|| false).expect("a tank");
        let mut cpu = Cpu::warm(&tank, 1);
        let run = Run {
            problem: &problem,
            room: &room,
            tank: &tank,
            skin: &skin,
            plan: &Warming::default(),
            started: Instant::now(),
        };
        let set = AtomicBool::new(true);
        let cancelled = Control::none().with_cancel(&set);
        assert_eq!(run.too_fast(&mut cpu, &Control::none()), Ok(None));
        assert_eq!(
            run.too_fast(&mut cpu, &cancelled),
            Err(FlowError::Cancelled)
        );

        let warmth = cpu.warmth.as_mut().expect("the heat");
        let tear = |after: Duration| {
            Some(Tear {
                stop: &set,
                began: Instant::now(),
                after,
            })
        };
        // On one thread and on two; a step that is short yet ends first.
        for threads in [1, 2] {
            assert!(warmth.step(0, threads, false, tear(Duration::from_secs(3600))));
            assert!(!warmth.step(0, threads, false, tear(Duration::ZERO)));
        }
    }

    /// A device that stops within a batch: what the last balance found is kept
    /// once there is something worth it, nothing before (mitcad#7126).
    #[test]
    fn a_batch_cut_short_by_a_cancel_keeps_what_there_is() {
        let problem = cube();
        let room = Room::new(&problem, 1.0).expect("a room");
        let (tank, skin) = room.tank(1, &|| false).expect("a tank");
        // Nothing but the cancel ends it.
        let plan = Warming {
            settle: 1000.0,
            most: 3000.0,
            ..Warming::default()
        };
        let after = |lengths: f64| {
            // Only the device sees this flag, so that it is the one to stop.
            let flag = AtomicBool::new(false);
            let devices = Control::none().with_cancel(&flag);
            let (mut backend, gpu) =
                backend_of(&tank, &devices, Compute::Cpu).expect("the first state");
            let watch = |p: Progress| {
                if p.travel > lengths {
                    flag.store(true, Ordering::Relaxed);
                }
            };
            let run = Run {
                problem: &problem,
                room: &room,
                tank: &tank,
                skin: &skin,
                plan: &plan,
                started: Instant::now(),
            };
            let control = Control::none().with_progress(&watch);
            run.steps(backend.as_mut(), gpu, &control)
        };
        assert_eq!(after(1.0).err(), Some(FlowError::Cancelled));
        let Ok(Outcome::Done(kept)) = after(KEPT + 0.1) else {
            panic!("nothing was kept");
        };
        assert_eq!(kept.flow.ended, Ended::Stopped);
        assert!(kept.flow.travel > KEPT);
        assert!(kept.bodies[0].mean > 26.0, "{:?}", kept.bodies[0]);
        assert!(kept.bodies[0].air > 0.0, "{:?}", kept.bodies[0]);
    }

    #[test]
    fn a_solve_ends_when_little_is_still_to_come() {
        // Halved from window to window: as much again is to come.
        assert!(settled(0.0045, 0.00225));
        // Nearly as much as before each time: eight times it to come.
        assert!(!settled(0.0045, 0.004));
        assert!(!settled(0.02, 0.01));
        assert!(!settled(0.003, 0.0031));
        // The turning point of a swing: a warm cavity's heat, which then went on
        // by 2.7 %.
        assert!(!settled(0.0242, 0.00004));
        // The flutter of a flow that never holds still.
        assert!(settled(0.0002, 0.0003));
    }

    #[test]
    fn a_window_tells_the_heat_that_is_missing() {
        let body = |source: f64, air: f64, mean: f64| Balance {
            source,
            air,
            mean,
            ..Balance::default()
        };
        let mut window = Window::default();
        window.add(
            &[],
            &[body(10.0, 9.0, 40.0), body(0.0, 0.5, 20.0)],
            &[],
            &[],
        );
        window.add(
            &[],
            &[body(10.0, 9.4, 44.0), body(0.0, 0.5, 22.0)],
            &[],
            &[],
        );
        assert!((window.balance() + 0.03).abs() < 1e-12);
        assert_eq!(window.signals(&[false, false]), vec![1.0, 0.5]);
        assert_eq!(window.signals(&[true, false])[0], 1.0);
    }
}
