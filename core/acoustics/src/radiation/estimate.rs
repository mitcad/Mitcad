// SPDX-License-Identifier: MIT
//! How long a radiation takes and what it needs, and by that which way each
//! frequency is solved. The speeds are measured first, on a small product
//! and a small matrix, some tenths of a second in all.

use std::time::Instant;

use super::assemble::{Far, Flat, Side};
use super::direct::{self, Factors};
#[cfg(feature = "gpu")]
use super::gpu;
use super::kernel::Waves;
use super::lanes::Cpu;
use super::solve::{Mesher, active};
use super::{Method, RadiationProblem, RadiationSettings};
use crate::Complex;
use crate::control::{Brake, Control};
use crate::error::AcousticsError;
use crate::threads::pool;

/// One frequency's estimate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrequencyEstimate {
    /// Hz.
    pub frequency: f64,
    /// The elements solved for: of a half or a quarter of a symmetric box.
    pub elements: usize,
    /// How it will be solved.
    pub method: Method,
    /// Bytes.
    pub memory: u64,
    pub seconds: f64,
}

/// What a radiation will take.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    /// In all.
    pub seconds: f64,
    /// By the problem's frequencies.
    pub frequencies: Vec<FrequencyEstimate>,
    /// What the products will be worked out on.
    pub device: String,
    /// How many planes of symmetry the box is solved by.
    pub symmetries: usize,
}

/// The steps an iteration is taken to need.
const STEPS: f64 = 20.0;

/// Near elements of each one, about.
const NEIGHBOURS: f64 = 70.0;

/// Seconds of one thread for a near pair's integrals.
const NEAR_TIME: f64 = 3e-6;

/// How much longer a pair takes in double, in the matrix, than in lanes.
const DOUBLE: f64 = 6.0;

/// The fewest pairs of a product that gain from the GPU: below it the way
/// there and back takes longer.
#[cfg(feature = "gpu")]
pub(super) const GPU_PAIRS: f64 = 4e6;

/// The speeds of this computer.
#[derive(Clone, Copy, Debug)]
pub(super) struct Speeds {
    /// Pairs of a product in a second.
    cpu: f64,
    gpu: Option<f64>,
    /// Multiplications of real numbers with their additions in a second, in
    /// the matrix's factors.
    factors: f64,
    threads: f64,
}

/// What a frequency asks for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Size {
    pub(super) elements: usize,
    pub(super) images: usize,
    /// Kinds of symmetry with a source.
    pub(super) systems: usize,
    /// Right-hand sides in all.
    pub(super) solves: usize,
}

/// Sources without a pattern, for a product to be timed.
fn sample(count: usize) -> Flat {
    let number = |index: usize, by: usize| (index * by % 1021) as f32 / 1021.0;
    Flat {
        places: (0..count)
            .map(|i| [number(i, 131), number(i, 277), number(i, 499), 1e-6])
            .collect(),
        normals: vec![[0.6, 0.0, 0.8, 0.0]; count],
        count,
    }
}

fn timed(far: &mut dyn Far, count: usize, brake: Brake<'_>) -> Result<f64, AcousticsError> {
    let x = vec![Complex::new(1.0, 0.5); count];
    // Once to warm it up: the GPU's submissions find their size.
    far.product(Side::Pressure, &x, brake)?;
    let started = Instant::now();
    far.product(Side::Pressure, &x, brake)?;
    let seconds = started.elapsed().as_secs_f64().max(1e-6);
    Ok((count * count) as f64 / seconds)
}

impl Speeds {
    /// Measures them, on the calling pool's threads; `gpu` whether a GPU
    /// is in question, and then whether an emulated one is too.
    pub(super) fn measured(gpu: Option<bool>, brake: Brake<'_>) -> Result<Self, AcousticsError> {
        let waves = Waves::new(100.0, 0.3);
        let cpu = timed(&mut Cpu::of(&sample(4096), waves), 4096, brake)?;
        let n = 384;
        let entry = |at: usize| {
            let own = if at.is_multiple_of(n + 1) { 10.0 } else { 0.0 };
            Complex::from_polar(1.0, at as f64) + own
        };
        let matrix: Vec<Complex> = (0..n * n).map(entry).collect();
        let started = Instant::now();
        Factors::new(matrix, n, brake)?;
        let seconds = started.elapsed().as_secs_f64().max(1e-6);
        Ok(Self {
            cpu,
            gpu: match gpu {
                Some(software) => gpu_speed(software, waves, brake)?,
                None => None,
            },
            factors: 4.0 / 3.0 * (n as f64).powi(3) / seconds,
            threads: rayon::current_num_threads() as f64,
        })
    }

    /// The seconds of a product of so many pairs.
    fn product(&self, pairs: f64) -> f64 {
        let cpu = pairs / self.cpu;
        #[cfg(feature = "gpu")]
        if let Some(gpu) = self.gpu
            && pairs >= GPU_PAIRS
        {
            // The way there and back beside the work.
            return pairs / gpu + 2e-3;
        }
        cpu
    }

    fn seconds(&self, size: &Size, method: Method) -> f64 {
        let n = size.elements as f64;
        let pairs = n * n * size.images as f64;
        let near = n * NEIGHBOURS * NEAR_TIME / self.threads;
        let (systems, solves) = (size.systems as f64, size.solves as f64);
        let product = self.product(pairs);
        match method {
            Method::Direct => {
                let matrix = DOUBLE * pairs / self.cpu;
                let factors = 4.0 / 3.0 * n.powi(3) / self.factors;
                systems * (near + matrix + factors) + solves * (product + n * n * 4e-9)
            }
            _ => {
                let clusters = n * 64.0 * (size.images as f64 * 5e-8 + 6e-8) / self.threads;
                systems * (near + clusters) + solves * (STEPS + 3.0) * product
            }
        }
    }

    /// The way to solve a frequency within the memory: the quicker one of
    /// those that fit.
    pub(super) fn way(
        &self,
        size: &Size,
        settings: &RadiationSettings,
        brake: Brake<'_>,
    ) -> Result<(Method, u64, f64), AcousticsError> {
        let limit = brake.memory;
        let of = |method| (method, memory(size, method), self.seconds(size, method));
        let (direct, iterative) = (of(Method::Direct), of(Method::Iterative));
        let chosen = match settings.method {
            Method::Direct => direct,
            Method::Iterative => iterative,
            Method::Auto if direct.1 <= limit && direct.2 <= iterative.2 => direct,
            Method::Auto => iterative,
        };
        if chosen.1 > limit {
            return Err(AcousticsError::Memory {
                needed: chosen.1,
                limit,
            });
        }
        Ok(chosen)
    }
}

/// The bytes a way needs, about: the near integrals, and the matrix or the
/// clusters' factors with the iteration's vectors.
fn memory(size: &Size, method: Method) -> u64 {
    let n = size.elements as u64;
    let near = n * (NEIGHBOURS as u64) * 36;
    let places = n * size.images as u64 * 32;
    let own = match method {
        Method::Direct => direct::bytes(size.elements),
        _ => n * 16 * (64 + 2 * 60 + 8),
    };
    // The elements with their mirror images' places, and the results.
    own + near + places + n * 400
}

#[cfg(feature = "gpu")]
fn gpu_speed(
    software: bool,
    waves: Waves,
    brake: Brake<'_>,
) -> Result<Option<f64>, AcousticsError> {
    // An emulated one would take long for the larger product.
    let count = if software { 4096 } else { 16_384 };
    let Some(gpu) = gpu::open(software) else {
        return Ok(None);
    };
    let speed = gpu::OnGpu::new(gpu, &sample(count), waves)
        .and_then(|mut far| timed(&mut far, count, brake));
    match speed {
        Ok(speed) => Ok(Some(speed)),
        Err(AcousticsError::Cancelled) => Err(AcousticsError::Cancelled),
        // A GPU that stops at this is left alone.
        Err(_) => {
            gpu::forget_stopped();
            Ok(None)
        }
    }
}

#[cfg(not(feature = "gpu"))]
fn gpu_speed(
    _software: bool,
    _waves: Waves,
    _brake: Brake<'_>,
) -> Result<Option<f64>, AcousticsError> {
    Ok(None)
}

/// The estimate of each frequency, by the kinds of symmetry the sources have
/// at the first one; and the planes of symmetry.
pub(super) fn plan(
    problem: &RadiationProblem,
    settings: &RadiationSettings,
    speeds: &Speeds,
    mesher: &mut Mesher<'_>,
    brake: Brake<'_>,
) -> Result<(Vec<FrequencyEstimate>, usize), AcousticsError> {
    let lowest = problem.frequencies.iter().copied();
    let part = mesher.part(lowest.fold(f64::INFINITY, f64::min))?;
    let kinds = active(problem, mesher.surface(), &part, 0);
    let solves = kinds.iter().map(Vec::len).sum::<usize>();
    let images = part.images.len();
    let share = part.elements.len() as f64 / mesher.surface().triangles.len() as f64;
    let mut frequencies = Vec::with_capacity(problem.frequencies.len());
    for frequency in &problem.frequencies {
        brake.check()?;
        let elements = (mesher.count(*frequency) as f64 * share).round() as usize;
        let size = Size {
            elements,
            images,
            systems: kinds.iter().filter(|some| !some.is_empty()).count(),
            solves,
        };
        let (method, memory, seconds) = speeds.way(&size, settings, brake)?;
        let points = problem.points.len() as f64 * elements as f64 * images as f64;
        frequencies.push(FrequencyEstimate {
            frequency: *frequency,
            elements,
            method,
            memory,
            seconds: seconds + points * solves as f64 * 2e-7 / speeds.threads,
        });
    }
    Ok((frequencies, part.symmetries))
}

/// Works out what a radiation will take, without solving it: the time from
/// this computer's speed, measured first, with some 20 steps to an
/// iteration. A guide, right within a factor of two or so.
pub fn estimate(
    problem: &RadiationProblem,
    settings: &RadiationSettings,
    control: &Control,
) -> Result<Estimate, AcousticsError> {
    problem.check()?;
    let brake = control.brake();
    let gpu = settings.wants_gpu(control);
    let speeds = pool(control.threads())?.install(|| Speeds::measured(gpu, brake))?;
    let mut mesher = Mesher::new(problem, settings);
    let (frequencies, symmetries) = plan(problem, settings, &speeds, &mut mesher, brake)?;
    Ok(Estimate {
        seconds: frequencies.iter().map(|one| one.seconds).sum(),
        frequencies,
        device: gpu
            .filter(|_| speeds.gpu.is_some())
            .and_then(super::gpu_device)
            .unwrap_or_else(|| "CPU".to_owned()),
        symmetries,
    })
}
