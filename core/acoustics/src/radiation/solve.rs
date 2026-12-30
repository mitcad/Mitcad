// SPDX-License-Identifier: MIT
//! The frequencies one after another: a mesh for each, its symmetries, a
//! way to solve it, and what is kept of it.

use std::f64::consts::TAU;
use std::time::Instant;

use rayon::ThreadPool;
use rayon::prelude::*;

#[cfg(feature = "gpu")]
use super::assemble::Flat;
use super::assemble::{Far, Near, Side, Sources};
use super::direct::{Factors, matrix};
#[cfg(feature = "gpu")]
use super::estimate::GPU_PAIRS;
use super::estimate::{Size, Speeds, plan};
use super::field::at_point;
#[cfg(feature = "gpu")]
use super::gpu;
use super::iterate::{Clusters, solve as iterated, whole};
use super::kernel::Waves;
use super::lanes::Cpu;
use super::mirror::Part;
use super::{
    Compute, FrequencyResult, Method, Motion, RadiationProblem, RadiationResults,
    RadiationSettings, SurfaceSolution,
};
use crate::Complex;
use crate::control::{Brake, Control, Progress};
use crate::error::{AcousticsError, setup};
use crate::surface::{Finder, Surface};
use crate::threads::pool;
use crate::vector::{Vector, add, dot, length, scale, sub, unit};

/// The name of the GPU the products would run on; none when there is none
/// or it cannot be used. `software`: an adapter emulated on the CPU too.
pub fn gpu_device(software: bool) -> Option<String> {
    #[cfg(feature = "gpu")]
    {
        gpu::open(software).map(|gpu| gpu.name())
    }
    #[cfg(not(feature = "gpu"))]
    {
        let _ = software;
        None
    }
}

/// Why a GPU that is there cannot be used, for the log.
pub fn gpu_failure() -> Option<String> {
    #[cfg(feature = "gpu")]
    {
        gpu::failure()
    }
    #[cfg(not(feature = "gpu"))]
    {
        None
    }
}

impl Motion {
    pub(super) fn groups(&self) -> &[u32] {
        match self {
            Self::Piston { groups, .. } | Self::Mouth { groups } | Self::Walls { groups, .. } => {
                groups
            }
        }
    }

    /// The speed out of each triangle of a surface at one of the problem's
    /// frequencies.
    pub(super) fn speeds(&self, surface: &Surface, at: usize) -> Vec<Complex> {
        let none = Complex::new(0.0, 0.0);
        let normal = |triangle: usize| -> Vector {
            let whole = surface.cross(triangle);
            scale(whole, 1.0 / length(whole))
        };
        let groups = self.groups();
        let mut speeds = vec![none; surface.triangles.len()];
        let of_group = |triangle: &usize| groups.contains(&surface.groups[*triangle]);
        let own = (0..surface.triangles.len()).filter(of_group);
        match self {
            Self::Piston { direction, .. } => {
                let along = unit(*direction).unwrap_or([0.0; 3]);
                for triangle in own {
                    speeds[triangle] = Complex::from(dot(along, normal(triangle)));
                }
            }
            Self::Mouth { .. } => {
                for triangle in own {
                    speeds[triangle] = Complex::new(1.0, 0.0);
                }
            }
            Self::Walls {
                walls,
                speeds: amplitudes,
                ..
            } => {
                let finder = Finder::new(&walls.nodes, &walls.triangles);
                for triangle in own {
                    let Some(place) = finder.nearest(surface.centroid(triangle)) else {
                        continue;
                    };
                    let nodes = walls.triangles[place.triangle];
                    let out = normal(triangle);
                    let moved = |shape: &[Vector]| {
                        let at = (0..3).fold([0.0; 3], |sum, k| {
                            add(sum, scale(shape[nodes[k] as usize], place.weights[k]))
                        });
                        dot(at, out)
                    };
                    speeds[triangle] = walls
                        .modes
                        .iter()
                        .zip(amplitudes.iter())
                        .map(|(mode, amplitudes)| amplitudes[at] * moved(&mode.shape))
                        .sum();
                }
            }
        }
        speeds
    }
}

impl RadiationSettings {
    /// Whether a GPU is in question, and then whether one emulated on the
    /// CPU is too.
    pub(super) fn wants_gpu(&self, control: &Control) -> Option<bool> {
        match self.compute {
            Compute::Auto => control.gpu_allowed().then_some(false),
            Compute::Cpu => None,
            Compute::Gpu => Some(true),
        }
    }
}

impl RadiationProblem {
    pub(super) fn check(&self) -> Result<(), AcousticsError> {
        if self.surfaces.is_empty() {
            return setup("the loudspeaker has no outer surface");
        }
        for surface in &self.surfaces {
            surface.check()?;
        }
        if self.sources.is_empty() {
            return setup("nothing on the loudspeaker's outside moves");
        }
        if self.frequencies.is_empty() {
            return setup("the radiation has no frequency");
        }
        if self
            .frequencies
            .iter()
            .any(|f| !(*f > 0.0 && f.is_finite()))
        {
            return setup("a frequency must be over zero");
        }
        for source in &self.sources {
            let there = |surface: &Surface| {
                let groups = source.groups();
                surface.groups.iter().any(|group| groups.contains(group))
            };
            if !self.surfaces.iter().all(there) {
                return setup("a cone, a port's mouth or a panel has no face on the outer surface");
            }
            match source {
                Motion::Piston { direction, .. } if unit(*direction).is_none() => {
                    return setup("a cone needs a direction to move along");
                }
                Motion::Walls { walls, speeds, .. } => {
                    walls.check()?;
                    let count = self.frequencies.len();
                    if speeds.len() != walls.modes.len()
                        || speeds.iter().any(|one| one.len() != count)
                    {
                        return setup(
                            "the walls' modes do not have a speed at each frequency of the radiation",
                        );
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// The mesh of each frequency, kept while the next one takes the same.
pub(super) struct Mesher<'a> {
    problem: &'a RadiationProblem,
    /// Elements to a wavelength.
    fine: f64,
    edges: Vec<f64>,
    surface: Surface,
    /// Half the way through the box.
    radius: f64,
}

impl<'a> Mesher<'a> {
    pub(super) fn new(problem: &'a RadiationProblem, settings: &RadiationSettings) -> Self {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for node in problem.surfaces.iter().flat_map(|one| &one.nodes) {
            for axis in 0..3 {
                low[axis] = low[axis].min(node[axis]);
                high[axis] = high[axis].max(node[axis]);
            }
        }
        Self {
            problem,
            fine: settings.elements_per_wavelength.max(1.0),
            edges: problem.surfaces.iter().map(Surface::longest_edge).collect(),
            surface: Surface::default(),
            radius: 0.5 * length(sub(high, low)),
        }
    }

    fn mesh(&self, frequency: f64) -> Surface {
        let longest = self.problem.air.wavelength(frequency) / self.fine;
        let within = |edge: &f64| *edge <= longest * (1.0 + 1e-9);
        match self.edges.iter().position(within) {
            Some(place) => self.problem.surfaces[place].clone(),
            None => self.problem.surfaces[self.edges.len() - 1].refined(longest),
        }
    }

    /// The triangles a frequency's mesh has.
    pub(super) fn count(&self, frequency: f64) -> usize {
        self.mesh(frequency).triangles.len()
    }

    /// The part to solve at a frequency; its surface is kept.
    pub(super) fn part(&mut self, frequency: f64) -> Result<Part, AcousticsError> {
        self.surface = self.mesh(frequency);
        Part::new(&self.surface, &self.problem.floors, &self.problem.symmetry)
    }

    /// The whole surface of the last part.
    pub(super) fn surface(&self) -> &Surface {
        &self.surface
    }
}

fn largest(values: &[Complex]) -> f64 {
    values.iter().fold(0.0f64, |m, v| m.max(v.norm()))
}

/// For each kind of symmetry the sources that have a part of it: their
/// places, by their speeds at one of the frequencies.
pub(super) fn active(
    problem: &RadiationProblem,
    surface: &Surface,
    part: &Part,
    at: usize,
) -> Vec<Vec<usize>> {
    let speeds: Vec<Vec<Complex>> = problem
        .sources
        .iter()
        .map(|source| source.speeds(surface, at))
        .collect();
    (0..part.whole.len())
        .map(|odd| {
            (0..speeds.len())
                .filter(|source| {
                    let own = part.split(&speeds[*source], odd);
                    largest(&own) > ODD * largest(&speeds[*source])
                })
                .collect()
        })
        .collect()
}

/// A part of a source smaller than this share of it is rounding: what a
/// mirror image's mesh differs by.
const ODD: f64 = 1e-6;

/// What the products are worked out on, by sizes and by what works.
struct Devices {
    compute: Compute,
    /// Whether the automatic choice may still take the GPU.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    gpu: bool,
}

impl Devices {
    /// The products of a system. A GPU that cannot be opened is an error
    /// only when it was asked for.
    fn far(&mut self, sources: &Sources<'_>) -> Result<Box<dyn Far>, AcousticsError> {
        #[cfg(feature = "gpu")]
        {
            let pairs = (sources.count() as f64).powi(2) * sources.part.images.len() as f64;
            let (wanted, software) = match self.compute {
                Compute::Cpu => (false, false),
                Compute::Gpu => (true, true),
                Compute::Auto => (self.gpu && pairs >= GPU_PAIRS, false),
            };
            if wanted {
                match gpu::open(software) {
                    Some(opened) => {
                        match gpu::OnGpu::new(opened, &Flat::new(sources), sources.waves) {
                            Ok(far) => return Ok(Box::new(far)),
                            Err(error) => self.failed(error)?,
                        }
                    }
                    None if software => return Err(AcousticsError::NoGpu),
                    None => self.gpu = false,
                }
            }
        }
        #[cfg(not(feature = "gpu"))]
        if self.compute == Compute::Gpu {
            return Err(AcousticsError::NoGpu);
        }
        Ok(Box::new(Cpu::new(sources)))
    }

    /// Takes an error of the GPU: the automatic choice goes on with the CPU,
    /// which gives the same numbers.
    fn failed(&mut self, error: AcousticsError) -> Result<(), AcousticsError> {
        let of_gpu = matches!(error, AcousticsError::GpuStopped(_));
        if !(of_gpu && self.compute == Compute::Auto) {
            return Err(error);
        }
        #[cfg(feature = "gpu")]
        gpu::forget_stopped();
        self.gpu = false;
        Ok(())
    }
}

/// The pressures of some right-hand sides of one kind of symmetry.
struct Answers {
    pressures: Vec<Vec<Complex>>,
    steps: usize,
    device: String,
}

/// What a way has ready for any right-hand side.
enum Ready {
    Direct(Factors),
    Iterative(Clusters),
}

/// Solves one kind of symmetry for some slopes `∂p/∂n`; `told` hears of each
/// that is ready.
fn solved(
    sources: &Sources<'_>,
    slopes: &[Vec<Complex>],
    (method, tolerance): (Method, f64),
    devices: &mut Devices,
    threads: &ThreadPool,
    brake: Brake<'_>,
    told: &mut dyn FnMut(),
) -> Result<Answers, AcousticsError> {
    let (near, ready) = threads.install(|| -> Result<_, AcousticsError> {
        let near = sources.near(brake)?;
        let ready = if method == Method::Direct {
            let values = matrix(sources, &near, brake)?;
            Ready::Direct(Factors::new(values, sources.count(), brake)?)
        } else {
            Ready::Iterative(Clusters::new(sources, &near, brake)?)
        };
        Ok((near, ready))
    })?;
    let mut far = devices.far(sources)?;
    let mut answers = Answers {
        pressures: Vec::with_capacity(slopes.len()),
        steps: 0,
        device: String::new(),
    };
    while answers.pressures.len() < slopes.len() {
        brake.check()?;
        let slope = &slopes[answers.pressures.len()];
        let answer = threads.install(|| {
            answer(
                &ready,
                sources,
                far.as_mut(),
                &near,
                slope,
                tolerance,
                brake,
            )
        });
        match answer {
            Ok((pressure, steps)) => {
                answers.steps = answers.steps.max(steps);
                answers.pressures.push(pressure);
                told();
            }
            // The same once more on the CPU, or the error itself.
            Err(error) => {
                devices.failed(error)?;
                far = devices.far(sources)?;
            }
        }
    }
    answers.device = match ready {
        // Its factors are the CPU's, whatever its right side ran on.
        Ready::Direct(_) => "CPU".to_owned(),
        Ready::Iterative(_) => far.device(),
    };
    Ok(answers)
}

fn answer(
    ready: &Ready,
    sources: &Sources<'_>,
    far: &mut dyn Far,
    near: &Near,
    slope: &[Complex],
    tolerance: f64,
    brake: Brake<'_>,
) -> Result<(Vec<Complex>, usize), AcousticsError> {
    let right = whole(far, near, Side::Speed, slope, brake)?;
    match ready {
        Ready::Direct(factors) => Ok((factors.solve(right), 0)),
        Ready::Iterative(clusters) => {
            iterated(sources, far, near, clusters, &right, tolerance, brake)
        }
    }
}

/// One kind of symmetry's solution: the sources that have it, their
/// pressures and their slopes on the part's elements.
struct Kind {
    odd: usize,
    sources: Vec<usize>,
    pressures: Vec<Vec<Complex>>,
    slopes: Vec<Vec<Complex>>,
}

/// How far a run is, told by the estimate of each frequency and corrected by
/// the time taken so far.
struct Clock<'c, 'a> {
    control: &'c Control<'a>,
    started: Instant,
    done: f64,
    whole: f64,
}

impl Clock<'_, '_> {
    fn tell(&self, more: f64, frequency: f64) {
        let done = self.done + more;
        let fraction = (done / self.whole).clamp(0.0, 1.0);
        let passed = self.started.elapsed().as_secs_f64();
        self.control.report(Progress {
            fraction,
            seconds_left: (fraction > 0.0).then(|| passed * (1.0 - fraction) / fraction),
            frequency: Some(frequency),
        });
    }
}

fn run(
    problem: &RadiationProblem,
    settings: &RadiationSettings,
    control: &Control,
    left: &[usize],
    results: &mut RadiationResults,
    keep: &mut dyn FnMut(&FrequencyResult),
) -> Result<(), AcousticsError> {
    if left.is_empty() {
        return Ok(());
    }
    let brake = control.brake();
    brake.check()?;
    let threads = pool(control.threads())?;
    let gpu = settings.wants_gpu(control);
    let speeds = threads.install(|| Speeds::measured(gpu, brake))?;
    let mut mesher = Mesher::new(problem, settings);
    let (planned, _) = plan(problem, settings, &speeds, &mut mesher, brake)?;
    let mut devices = Devices {
        compute: settings.compute,
        gpu: gpu.is_some(),
    };
    let mut clock = Clock {
        control,
        started: Instant::now(),
        done: 0.0,
        whole: left.iter().map(|at| planned[*at].seconds).sum(),
    };
    for at in left {
        brake.check()?;
        let frequency = problem.frequencies[*at];
        clock.tell(0.0, frequency);
        let part = mesher.part(frequency)?;
        let surface = mesher.surface();
        let waves = Waves::new(problem.air.wave_number(frequency), mesher.radius);
        // ∂p/∂n of a speed of 1: −jωρ.
        let slope = Complex::new(0.0, -TAU * frequency * problem.air.density);
        let motions: Vec<Vec<Complex>> = problem
            .sources
            .iter()
            .map(|source| source.speeds(surface, *at))
            .collect();
        let kinds: Vec<(usize, Vec<usize>)> = active(problem, surface, &part, *at)
            .into_iter()
            .enumerate()
            .filter(|(_, sources)| !sources.is_empty())
            .collect();
        let size = Size {
            elements: part.elements.len(),
            images: part.images.len(),
            systems: kinds.len(),
            solves: kinds.iter().map(|(_, sources)| sources.len()).sum(),
        };
        let (method, ..) = speeds.way(&size, settings, brake)?;
        let share = planned[*at].seconds / size.solves.max(1) as f64;
        let mut ready = 0.0;
        let mut found = Vec::with_capacity(kinds.len());
        let (mut steps, mut device) = (0, "CPU".to_owned());
        for (odd, sources) in kinds {
            let slopes: Vec<Vec<Complex>> = sources
                .iter()
                .map(|source| {
                    let own = part.split(&motions[*source], odd);
                    own.iter().map(|v| v * slope).collect()
                })
                .collect();
            let system = Sources {
                part: &part,
                waves,
                odd,
            };
            let answers = solved(
                &system,
                &slopes,
                (method, settings.tolerance),
                &mut devices,
                &threads,
                brake,
                &mut || {
                    ready += share;
                    clock.tell(ready, frequency);
                },
            )
            .map_err(|error| match error {
                AcousticsError::NotConverged { residual, .. } => AcousticsError::NotConverged {
                    frequency,
                    residual,
                },
                other => other,
            })?;
            steps = steps.max(answers.steps);
            device = answers.device;
            found.push(Kind {
                odd,
                sources,
                pressures: answers.pressures,
                slopes,
            });
        }
        let result = FrequencyResult {
            frequency,
            pressure: threads.install(|| at_points(problem, &part, &found, waves.k, brake)),
            load: load(problem.sources.len(), &part, &found, slope),
            elements: part.elements.len(),
            method,
            device,
            iterations: steps,
            surface: settings
                .keep_surfaces
                .then(|| kept(surface, &part, &found, slope, problem.sources.len())),
        };
        brake.check()?;
        keep(&result);
        results.solved.push(result);
        clock.done += planned[*at].seconds;
    }
    Ok(())
}

/// The pressures at the problem's points, by source.
fn at_points(
    problem: &RadiationProblem,
    part: &Part,
    kinds: &[Kind],
    k: f64,
    brake: Brake<'_>,
) -> Vec<Vec<Complex>> {
    let none = Complex::new(0.0, 0.0);
    let mut pressure = vec![vec![none; problem.points.len()]; problem.sources.len()];
    for kind in kinds {
        let pairs: Vec<(&[Complex], &[Complex])> = kind
            .pressures
            .iter()
            .zip(&kind.slopes)
            .map(|(p, q)| (p.as_slice(), q.as_slice()))
            .collect();
        let by_point: Vec<Vec<Complex>> = problem
            .points
            .par_iter()
            .map(|x| {
                if brake.pressed() {
                    return vec![none; pairs.len()];
                }
                at_point(&part.elements, &part.images, kind.odd, k, &pairs, *x)
            })
            .collect();
        for (place, source) in kind.sources.iter().enumerate() {
            for (sum, all) in pressure[*source].iter_mut().zip(&by_point) {
                *sum += all[place];
            }
        }
    }
    pressure
}

/// `∫ p_j v_i* dS` over the whole outside: two parts of different symmetry
/// give nothing together.
fn load(count: usize, part: &Part, kinds: &[Kind], slope: Complex) -> Vec<Vec<Complex>> {
    let mut load = vec![vec![Complex::new(0.0, 0.0); count]; count];
    let sides = part.whole.len() as f64;
    for kind in kinds {
        for (i, moving) in kind.sources.iter().zip(&kind.slopes) {
            for (j, pressure) in kind.sources.iter().zip(&kind.pressures) {
                let sum: Complex = pressure
                    .iter()
                    .zip(moving)
                    .zip(&part.elements.areas)
                    .map(|((p, q), area)| p * (q / slope).conj() * area)
                    .sum();
                load[*i][*j] += sum * sides;
            }
        }
    }
    load
}

/// The whole outside with every source's pressure and speed on it.
fn kept(
    surface: &Surface,
    part: &Part,
    kinds: &[Kind],
    slope: Complex,
    sources: usize,
) -> SurfaceSolution {
    let count = part.elements.len();
    let whole = count * part.whole.len();
    let none = Complex::new(0.0, 0.0);
    let mut solution = SurfaceSolution {
        surface: Surface {
            nodes: Vec::with_capacity(3 * whole),
            triangles: Vec::with_capacity(whole),
            groups: Vec::with_capacity(whole),
        },
        pressure: vec![Vec::new(); sources],
        speed: vec![Vec::new(); sources],
    };
    for image in part.images.iter().filter(|image| image.above) {
        for element in 0..count {
            let first = solution.surface.nodes.len() as u32;
            let corners = image.corners(&part.elements.corners[element]);
            solution.surface.nodes.extend(corners);
            solution
                .surface
                .triangles
                .push([first, first + 1, first + 2]);
            let triangle = part.whole[image.symmetries][element] as usize;
            solution.surface.groups.push(surface.groups[triangle]);
        }
        let begin = solution.surface.triangles.len() - count;
        for source in 0..sources {
            solution.pressure[source].resize(begin + count, none);
            solution.speed[source].resize(begin + count, none);
        }
        for kind in kinds {
            let sign = image.sign(kind.odd);
            for (place, source) in kind.sources.iter().enumerate() {
                for element in 0..count {
                    let at = begin + element;
                    solution.pressure[*source][at] += kind.pressures[place][element] * sign;
                    solution.speed[*source][at] += kind.slopes[place][element] / slope * sign;
                }
            }
        }
    }
    solution
}

/// Solves the frequencies not solved in `so_far` yet, ascending or as the
/// problem has them, and calls `keep` with each as it is ready. A stop by
/// the control's cancel flag is no error: what is solved comes back, not
/// complete, and goes on from there when it is given back.
///
/// `so_far` must be of the same problem but for its frequencies.
pub fn solve_radiation(
    problem: &RadiationProblem,
    settings: &RadiationSettings,
    control: &Control,
    so_far: RadiationResults,
    keep: &mut dyn FnMut(&FrequencyResult),
) -> Result<RadiationResults, AcousticsError> {
    problem.check()?;
    if !(settings.tolerance > 0.0 && settings.tolerance < 0.1) {
        return setup("the radiation needs a tolerance between 0 and 0.1");
    }
    let mut results = so_far;
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b;
    let left: Vec<usize> = (0..problem.frequencies.len())
        .filter(|at| {
            let wanted = problem.frequencies[*at];
            !results.solved.iter().any(|one| {
                same(one.frequency, wanted) && one.pressure.len() == problem.sources.len()
            })
        })
        .collect();
    // What was solved for other sources is solved again.
    results
        .solved
        .retain(|one| one.pressure.len() == problem.sources.len());
    let done = run(problem, settings, control, &left, &mut results, keep);
    results
        .solved
        .sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
    match done {
        Ok(()) => results.complete = true,
        Err(AcousticsError::Cancelled) => results.complete = false,
        Err(error) => return Err(error),
    }
    Ok(results)
}
