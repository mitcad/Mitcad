// SPDX-License-Identifier: MIT
//! Vibration response (mitcad#6433): how strongly held bodies shake, and how
//! large their stress gets, when loads swing or the supports shake over a
//! range of frequencies, and under random shaking of the supports.
//!
//! By superposition of the modes (Craig and Kurdila, "Fundamentals of
//! Structural Dynamics", 2nd ed., chapters 10 and 11): with the
//! mass-normalised modes `φ_r` of `K φ = ω_r² M φ` and forces
//! `Re(F e^{iωt})` the displacement is `Re(U e^{iωt})`,
//!
//! `U(ω) = Σ_r φ_r (φ_rᵀ F) / (ω_r² − ω² + 2 i ζ_r ω_r ω) + U_rest(ω)`,
//!
//! each mode with its own share of critical damping `ζ_r`. The modes up to
//! [`MODE_REACH`] times the highest frequency are computed. The ones left
//! out are far above it and follow the forces nearly at rest: their static
//! part `u_0 = K⁻¹ F − Σ_r φ_r (φ_rᵀ F) / ω_r²` is added (the mode
//! acceleration method, section 11.4 there), with the next terms of its
//! series in the frequency, `U_rest = Σ_j ω^{2j} (K⁻¹ M)^j u_0`
//! ([`REST_TERMS`] of them), without damping.
//!
//! Shaken supports move together along one direction. The displacement is
//! then the one relative to them, which is what stresses the bodies: the
//! forces are `−M d a` of the supports' acceleration `a` (section 11.5
//! there: the same forces as gravity's, so point masses are among them), and
//! the acceleration told is the bodies' own, the supports' added.
//!
//! The stress swings with all its components at one frequency but not
//! together, so its von Mises stress is an ellipse's radius over a period:
//! the largest one of the period is found in closed form ([`swing`]).
//!
//! Random shaking is given by the spectral density of the supports'
//! acceleration. The mean square of a displacement or an acceleration is the
//! integral of its own density; the mean square of the von Mises stress is
//! the same quadratic form of the stresses' covariance (Segalman, Fulcher,
//! Reese and Field, "An Efficient Method for Calculating RMS von Mises Stress
//! in a Random Vibration Environment", Sandia SAND98-0260). Everything goes
//! through the modes' covariance, a small matrix.

use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_vec3::{self as v3, Vec3};

use super::{ModalSettings, ModeRequest, Modes, Participation, flat, mass_times, modes_of};
use crate::analysis::StaticSolution;
use crate::compute::dot;
use crate::control::{Control, Stage};
use crate::element::{self, NODE_NATURAL};
use crate::error::FeaError;
use crate::linalg::symmetric_eigen;
use crate::loads;
use crate::material::Elastic;
use crate::mesh::Mesh;
use crate::probe::Location;
use crate::setup::{Load, LoadKind, StaticProblem};
use crate::solver::{Method, SolverSettings};
use crate::tensor::SymTensor;

#[cfg(test)]
mod tests;

/// The modes are computed up to this many times the highest frequency.
pub const MODE_REACH: f64 = 2.0;
/// The terms of the series for the modes left out.
pub const REST_TERMS: usize = 3;
/// The smallest and the largest share of critical damping taken.
pub const LEAST_DAMPING: f64 = 1e-4;
pub const MOST_DAMPING: f64 = 0.5;
/// The points spread evenly (by ratio) over the range, before those around
/// the natural frequencies.
const EVEN_POINTS: usize = 60;
/// Where the points around a natural frequency are, in shares of damping
/// times the frequency: the resonance's curve is `1 / √(1 + t²)` there.
const AROUND: [f64; 13] = [
    0.0, 0.25, 0.5, 0.8, 1.2, 1.8, 2.7, 4.0, 6.0, 9.0, 14.0, 22.0, 35.0,
];
/// Gauss and Legendre's five points on (−1, 1) and their weights.
const GAUSS5: [(f64, f64); 5] = [
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (-0.538_469_310_105_683, 0.478_628_670_499_366_5),
    (0.0, 0.568_888_888_888_888_9),
    (0.538_469_310_105_683, 0.478_628_670_499_366_5),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

/// A complex number: a swinging value `Re(z e^{iωt})`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// Its amplitude.
    pub fn size(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// Its phase in radians: how far it is ahead.
    pub fn phase(self) -> f64 {
        self.im.atan2(self.re)
    }

    pub fn scaled(self, factor: f64) -> Self {
        Self::new(self.re * factor, self.im * factor)
    }

    fn over(self, other: Self) -> Self {
        let size = other.re * other.re + other.im * other.im;
        Self::new(
            (self.re * other.re + self.im * other.im) / size,
            (self.im * other.re - self.re * other.im) / size,
        )
    }
}

impl std::ops::Mul for Complex {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::new(
            self.re * other.re - self.im * other.im,
            self.re * other.im + self.im * other.re,
        )
    }
}

impl std::ops::AddAssign for Complex {
    fn add_assign(&mut self, other: Self) {
        self.re += other.re;
        self.im += other.im;
    }
}

/// How the supports' motion is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseMotion {
    Displacement,
    Speed,
    Acceleration,
}

/// What shakes the bodies.
#[derive(Clone, Debug, PartialEq)]
pub enum Excitation {
    /// The problem's loads, each `F cos(ωt + φ)`: φ per load, radians.
    Loads { phases: Vec<f64> },
    /// The supports moving together along a unit direction, with the same
    /// amplitude at every frequency.
    Base {
        direction: Vec3,
        motion: BaseMotion,
        size: f64,
    },
    /// The supports shaking at random along a unit direction: the spectral
    /// density of their acceleration, `[frequency, density]` with rising
    /// frequencies (Hz, squared acceleration per Hz), straight between its
    /// points on logarithmic scales.
    Random {
        direction: Vec3,
        spectrum: Vec<[f64; 2]>,
    },
}

impl Excitation {
    /// The direction the supports shake in.
    pub fn base_direction(&self) -> Option<Vec3> {
        match self {
            Self::Loads { .. } => None,
            Self::Base { direction, .. } | Self::Random { direction, .. } => Some(*direction),
        }
    }

    /// What the unit forces are multiplied by at an angular frequency: 1 for
    /// loads, the supports' acceleration for a shaken base, for a random one
    /// the root of its density (so that a square of a response is a density).
    fn drive(&self, omega: f64) -> Complex {
        match self {
            Self::Loads { .. } => Complex::new(1.0, 0.0),
            Self::Base { motion, size, .. } => match motion {
                BaseMotion::Displacement => Complex::new(-omega * omega * size, 0.0),
                BaseMotion::Speed => Complex::new(0.0, omega * size),
                BaseMotion::Acceleration => Complex::new(*size, 0.0),
            },
            Self::Random { spectrum, .. } => {
                Complex::new(density_at(spectrum, omega / (2.0 * PI)).sqrt(), 0.0)
            }
        }
    }
}

/// A spectrum's density at a frequency; none outside it.
pub fn density_at(spectrum: &[[f64; 2]], frequency: f64) -> f64 {
    // The ends as the range's own numbers have them, after a round trip
    // through the angular frequency.
    let near = 1e-9 * frequency;
    let (Some(first), Some(last)) = (spectrum.first(), spectrum.last()) else {
        return 0.0;
    };
    if frequency < first[0] - near || frequency > last[0] + near {
        return 0.0;
    }
    let after = spectrum.partition_point(|p| p[0] < frequency);
    match (
        after.checked_sub(1).map(|i| spectrum[i]),
        spectrum.get(after),
    ) {
        (Some([f0, s0]), Some([f1, s1])) => {
            let share = (frequency / f0).ln() / (f1 / f0).ln();
            (s0.ln() + share * (s1 / s0).ln()).exp()
        }
        (None, Some(point)) => point[1],
        (Some(point), None) => point[1],
        (None, None) => 0.0,
    }
}

/// A vibration analysis' settings.
#[derive(Clone, Debug, PartialEq)]
pub struct VibrationSettings {
    pub excitation: Excitation,
    /// The range of frequencies, Hz; the spectrum's own for a random one.
    pub from: f64,
    pub to: f64,
    /// The share of critical damping of every mode without its own.
    pub damping: f64,
    /// Modes (from 0, the lowest) with a share of their own.
    pub mode_damping: Vec<(usize, f64)>,
}

/// A mode as the response uses it.
#[derive(Clone, Debug, PartialEq)]
pub struct VibrationMode {
    /// ω².
    pub eigenvalue: f64,
    /// Its share of critical damping.
    pub damping: f64,
    /// See [`super::ModeInfo::effective_mass`].
    pub effective_mass: [f64; 6],
    /// `φᵀ F` of the unit forces.
    pub force: Complex,
    /// The displacement of every node, mass-normalised.
    pub shape: Vec<Vec3>,
}

impl VibrationMode {
    /// The natural frequency, Hz.
    pub fn frequency(&self) -> f64 {
        self.eigenvalue.max(0.0).sqrt() / (2.0 * PI)
    }
}

/// A term of the modes left out.
#[derive(Clone, Debug, PartialEq)]
pub struct RestTerm {
    /// Of the forces' part a quarter period ahead, else of the one in step.
    pub ahead: bool,
    /// It grows with this power of ω².
    pub order: u32,
    /// The displacement of every node.
    pub shape: Vec<Vec3>,
}

/// The largest value at any node and where.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Largest {
    pub value: f64,
    pub node: usize,
}

impl Largest {
    fn take(&mut self, value: f64, node: usize) {
        if value > self.value {
            *self = Self { value, node };
        }
    }
}

/// The largest amplitudes at one frequency.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrequencyPoint {
    /// Hz.
    pub frequency: f64,
    /// Von Mises.
    pub stress: Largest,
    /// Relative to shaken supports.
    pub displacement: Largest,
    /// Shaken supports' own among it.
    pub acceleration: Largest,
}

/// The largest amplitudes of the whole range, by node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Envelope {
    pub stress: Vec<f64>,
    /// The frequency each node's stress is the largest at, Hz.
    pub stress_frequency: Vec<f64>,
    pub displacement: Vec<f64>,
    pub acceleration: Vec<f64>,
}

/// The root mean squares of a random vibration, by node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RandomFields {
    /// Von Mises.
    pub stress: Vec<f64>,
    /// Along X, Y and Z, relative to the supports.
    pub displacement: Vec<Vec3>,
    /// Along X, Y and Z, the supports' own among it.
    pub acceleration: Vec<Vec3>,
}

/// What a vibration analysis found.
#[derive(Clone, Debug, PartialEq)]
pub struct VibrationResults {
    pub excitation: Excitation,
    pub from: f64,
    pub to: f64,
    /// The modes up to [`MODE_REACH`] times the highest frequency, the lowest
    /// first.
    pub modes: Vec<VibrationMode>,
    pub rest: Vec<RestTerm>,
    /// See [`super::EigenSummary::total_mass`].
    pub total_mass: [f64; 6],
    /// Each body's elastic constants (λ and μ).
    pub elastic: Vec<[f64; 2]>,
    /// By rising frequency; none for a random vibration.
    pub points: Vec<FrequencyPoint>,
    /// Empty for a random vibration.
    pub envelope: Envelope,
    /// Of a random vibration only.
    pub random: Option<RandomFields>,
}

/// A solved vibration analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct VibrationSolution {
    pub results: VibrationResults,
    /// No cases: the solver's figures.
    pub solution: StaticSolution,
}

/// The displacement of every node at one frequency, `Re((re + i im) e^{iωt})`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swing {
    pub re: Vec<Vec3>,
    pub im: Vec<Vec3>,
}

impl Swing {
    /// The displacement at a phase of the period (radians).
    pub fn at(&self, phase: f64) -> Vec<Vec3> {
        let (sin, cos) = phase.sin_cos();
        self.re
            .iter()
            .zip(&self.im)
            .map(|(re, im)| v3::combine(*re, cos, *im, -sin))
            .collect()
    }
}

/// A place's swing at one frequency.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaceSwing {
    /// Relative to shaken supports, along X, Y and Z.
    pub displacement: [Complex; 3],
    /// Shaken supports' own among it.
    pub acceleration: [Complex; 3],
}

/// The largest size over a period of a vector swinging as
/// `Re((a + i b) e^{iθ})`.
pub fn largest_size<const N: usize>(a: &[f64; N], b: &[f64; N]) -> f64 {
    let (mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        aa += x * x;
        bb += y * y;
        ab += x * y;
    }
    swing(aa, bb, ab).0
}

/// Of a vector swinging as `Re((a + i b) e^{iθ})`, from `a·a`, `b·b` and
/// `a·b`: its largest size and the phase θ it has it at. Its square is
/// `½(aa + bb) + ½(aa − bb) cos 2θ − ab sin 2θ`.
pub fn swing(aa: f64, bb: f64, ab: f64) -> (f64, f64) {
    let half = 0.5 * (aa - bb);
    let size = (0.5 * (aa + bb) + half.hypot(ab)).max(0.0).sqrt();
    (size, 0.5 * (-ab).atan2(half))
}

/// A stress as the vector whose size is its von Mises stress.
pub fn von_mises_vector(s: &SymTensor) -> [f64; 6] {
    const HALF: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let shear = 3.0_f64.sqrt();
    let s = &s.0;
    [
        HALF * (s[0] - s[1]),
        HALF * (s[1] - s[2]),
        HALF * (s[2] - s[0]),
        shear * s[3],
        shear * s[4],
        shear * s[5],
    ]
}

/// The frequencies of a sweep: evenly by their ratio over the range, and
/// gathered around the natural frequencies in it, whose own are among them.
pub fn sweep(from: f64, to: f64, modes: &[(f64, f64)]) -> Vec<f64> {
    let inside = |f: &f64| *f > from && *f < to;
    let count = modes.iter().filter(|(f, _)| inside(f)).count();
    // Fewer around each where there are many.
    let step = match count {
        0..=25 => 1,
        26..=80 => 2,
        _ => 4,
    };
    let mut points: Vec<f64> = (1..EVEN_POINTS)
        .map(|i| from * (to / from).powf(i as f64 / EVEN_POINTS as f64))
        .collect();
    for (frequency, damping) in modes {
        for t in AROUND.iter().step_by(step) {
            // Not past where the curve of another shape begins.
            let away = (t * damping).min(0.6);
            points.push(frequency * (1.0 - away));
            points.push(frequency * (1.0 + away));
        }
    }
    points.retain(inside);
    points.push(from);
    points.push(to);
    points.sort_by(f64::total_cmp);
    points.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * *b);
    points
}

/// The stress at every node (averaged over its elements) of a displacement
/// of the nodes.
pub fn nodal_stress(
    mesh: &Mesh,
    elastic: &[[f64; 2]],
    displacement: &[Vec3],
) -> Result<Vec<SymTensor>, FeaError> {
    let mut sums = vec![SymTensor::default(); mesh.nodes.len()];
    let mut counts = vec![0u32; mesh.nodes.len()];
    for (index, tet) in mesh.elements.iter().enumerate() {
        let points = mesh.element_points(index);
        let u = tet.nodes.map(|node| displacement[node]);
        let [lambda, mu] = elastic[tet.body];
        for (node, xi) in tet.nodes.iter().zip(NODE_NATURAL) {
            let strain = element::strain_at(&points, &u, xi).ok_or_else(|| flat(index))?;
            let stress = element::stress_of(strain, Elastic { lambda, mu });
            sums[*node].add_scaled(&SymTensor(stress), 1.0);
            counts[*node] += 1;
        }
    }
    for (sum, count) in sums.iter_mut().zip(counts) {
        if count > 0 {
            *sum = SymTensor(sum.0.map(|x| x / f64::from(count)));
        }
    }
    Ok(sums)
}

/// Why the settings cannot be solved, in words.
fn check(problem: &StaticProblem, settings: &VibrationSettings) -> Result<(), FeaError> {
    let refused = |text: &str| Err(FeaError::Setup(text.to_owned()));
    let (from, to) = (settings.from, settings.to);
    if !(from.is_finite() && to.is_finite() && from > 0.0 && to > from) {
        return refused(
            "the frequency range needs a lowest frequency above 0 and below its highest",
        );
    }
    let taken = LEAST_DAMPING..=MOST_DAMPING;
    let own = settings.mode_damping.iter().map(|(_, damping)| damping);
    if std::iter::once(&settings.damping)
        .chain(own)
        .any(|damping| !taken.contains(damping))
    {
        return refused("the damping must be from 0.01 % to 50 % of critical damping");
    }
    let direction = settings.excitation.base_direction();
    if direction.is_some_and(|d| (v3::norm(d) - 1.0).abs() > 1e-9) {
        return refused("the shaking needs a direction");
    }
    match &settings.excitation {
        Excitation::Loads { phases } => {
            if phases.len() != problem.loads.len() || phases.iter().any(|p| !p.is_finite()) {
                return refused("every load needs a phase");
            }
            if let Some(load) = problem.loads.iter().find(|load| load.kind.on_mass()) {
                return Err(FeaError::Setup(format!(
                    "load {} does not swing: a vibration takes forces, pressures and moments",
                    load.name
                )));
            }
        }
        Excitation::Base { size, .. } => {
            if !(size.is_finite() && *size > 0.0) {
                return refused("the shaking needs a size above 0");
            }
        }
        Excitation::Random { spectrum, .. } => {
            let rising = spectrum.windows(2).all(|pair| pair[0][0] < pair[1][0]);
            let usable = spectrum.iter().flatten().all(|v| v.is_finite() && *v > 0.0);
            if spectrum.len() < 2 || !rising || !usable {
                return refused(
                    "the spectrum needs two points or more with rising frequencies and densities above 0",
                );
            }
        }
    }
    Ok(())
}

/// The nodal forces of a unit drive: the part in step and the one a quarter
/// period ahead.
fn unit_forces(
    problem: &StaticProblem,
    excitation: &Excitation,
) -> Result<[Vec<Vec3>; 2], FeaError> {
    let mesh = &problem.mesh;
    let density = |body: usize| problem.materials[problem.bodies[body].material].required_density();
    let mut parts = [
        vec![[0.0; 3]; mesh.nodes.len()],
        vec![[0.0; 3]; mesh.nodes.len()],
    ];
    match excitation {
        Excitation::Loads { phases } => {
            for (index, phase) in phases.iter().enumerate() {
                let nodal = loads::forces_of(mesh, &problem.loads, index, &density)?;
                for (part, factor) in parts.iter_mut().zip([phase.cos(), phase.sin()]) {
                    // A phase of half a period is a sign, not a remainder of
                    // the sine.
                    if factor.abs() < 1e-15 {
                        continue;
                    }
                    for (sum, force) in part.iter_mut().zip(&nodal) {
                        *sum = v3::add_scaled(*sum, *force, factor);
                    }
                }
            }
        }
        Excitation::Base { direction, .. } | Excitation::Random { direction, .. } => {
            // −M d: a gravity against the supports' unit acceleration, which
            // pulls the point masses too.
            let mut loads = problem.loads.clone();
            loads.push(Load {
                name: "base".to_owned(),
                kind: LoadKind::Gravity {
                    acceleration: v3::scale(*direction, -1.0),
                },
            });
            parts[0] = loads::forces_of(mesh, &loads, loads.len() - 1, &density)?;
        }
    }
    Ok(parts)
}

/// Solves a vibration analysis of `problem`: its supports, bonded contacts
/// and point masses, and its loads where they are what shakes it.
pub fn solve_vibration(
    problem: &StaticProblem,
    settings: &VibrationSettings,
    solver: &SolverSettings,
    control: &Control,
) -> Result<VibrationSolution, FeaError> {
    check(problem, settings)?;
    let request = ModalSettings {
        modes: ModeRequest::Range {
            min: 0.0,
            max: MODE_REACH * settings.to,
        },
        prestress: None,
    };
    let Modes {
        model,
        system,
        stiffness,
        mass,
        masses,
        pairs,
        ..
    } = modes_of(problem, &request, true, solver, control)?;
    let forces = unit_forces(problem, &settings.excitation)?.map(|f| system.on_equations(&f));
    if forces.iter().flatten().all(|f| *f == 0.0) {
        return Err(FeaError::Setup(
            "nothing shakes the bodies: every force is on a supported place".to_owned(),
        ));
    }
    // The modes' own values.
    let measure = Participation::of(problem, &model, &masses, control)?;
    let damping_of = |index: usize| {
        let own = settings
            .mode_damping
            .iter()
            .find(|(mode, _)| *mode == index);
        own.map_or(settings.damping, |(_, damping)| *damping)
    };
    let modes: Vec<VibrationMode> = pairs
        .iter()
        .enumerate()
        .map(|(index, (eigenvalue, vector))| {
            let shape = system.global(vector);
            let (participation, _) = measure.of_mode(problem, &model, &shape);
            VibrationMode {
                eigenvalue: *eigenvalue,
                damping: damping_of(index),
                effective_mass: participation.map(|g| g * g),
                force: Complex::new(dot(vector, &forces[0]), dot(vector, &forces[1])),
                shape,
            }
        })
        .collect();
    // The modes left out.
    let factor = system.factor(&stiffness, control)?;
    let times_mass = |x: &[f64]| {
        let mut y = mass_times(&mass, x);
        masses.add_product(x, &mut y);
        y
    };
    let mut rest = Vec::new();
    let parts = forces
        .iter()
        .filter(|f| f.iter().any(|v| *v != 0.0))
        .count();
    for (ahead, force) in [false, true].into_iter().zip(&forces) {
        if force.iter().all(|f| *f == 0.0) {
            continue;
        }
        let mut right = force.clone();
        for order in 0..REST_TERMS {
            control.check()?;
            control.report(
                Stage::Solve,
                rest.len() as f64 / (parts * REST_TERMS) as f64,
            );
            let mut x = factor.solve(&right, control)?;
            // Without the modes that are computed.
            let along = times_mass(&x);
            for (_, vector) in &pairs {
                let share = dot(vector, &along);
                for (value, own) in x.iter_mut().zip(vector) {
                    *value -= share * own;
                }
            }
            right = times_mass(&x);
            rest.push(RestTerm {
                ahead,
                order: order as u32,
                shape: system.global(&x),
            });
        }
    }
    control.report(Stage::Solve, 1.0);
    let (memory, dofs) = (system.memory.get(), system.count);
    drop(factor);
    let mut results = VibrationResults {
        excitation: settings.excitation.clone(),
        from: settings.from,
        to: settings.to,
        modes,
        rest,
        total_mass: measure.total,
        elastic: model.elastic.iter().map(|e| [e.lambda, e.mu]).collect(),
        points: Vec::new(),
        envelope: Envelope::default(),
        random: None,
    };
    // Every shape's stress and displacement at the nodes.
    let shapes = results.modes.len() + results.rest.len();
    let needed = (shapes * problem.mesh.nodes.len() * size_of::<[f64; 9]>()) as u64;
    if needed > solver.memory_limit {
        return Err(FeaError::TooLarge {
            dofs,
            needed,
            limit: solver.memory_limit,
        });
    }
    results.fill(&problem.mesh, control)?;
    Ok(VibrationSolution {
        results,
        solution: StaticSolution {
            cases: Vec::new(),
            method: Method::Direct,
            dofs,
            memory: memory.max(needed),
            // As the modal analysis': factorised directly, on the CPU.
            device: "CPU".to_owned(),
            gpu_full: None,
        },
    })
}

/// What a node does in every shape: its stress as [`von_mises_vector`] and
/// its displacement.
type NodeShape = [f64; 9];

/// The items `0..count` on the machine's cores, each core's slice through
/// `work`, the results in order.
fn on_cores<T: Send>(
    count: usize,
    work: impl Fn(std::ops::Range<usize>) -> Result<T, FeaError> + Sync,
) -> Result<Vec<T>, FeaError> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = count.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let work = &work;
        let handles: Vec<_> = (0..count)
            .step_by(share)
            .map(|first| scope.spawn(move || work(first..(first + share).min(count))))
            .collect();
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(out) => out,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    })
}

fn stopped(cancel: Option<&AtomicBool>) -> Result<(), FeaError> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        Err(FeaError::Cancelled)
    } else {
        Ok(())
    }
}

/// Both parts of a sum of a node's shapes by complex factors.
fn summed(shapes: &[NodeShape], factors: &[Complex]) -> [NodeShape; 2] {
    let (mut re, mut im) = ([0.0; 9], [0.0; 9]);
    for (shape, factor) in shapes.iter().zip(factors) {
        for k in 0..9 {
            re[k] += factor.re * shape[k];
            im[k] += factor.im * shape[k];
        }
    }
    [re, im]
}

/// The first `N` of `values` from `at`.
fn part<const N: usize>(values: &NodeShape, at: usize) -> [f64; N] {
    std::array::from_fn(|k| values[at + k])
}

impl VibrationResults {
    /// The natural frequencies with their damping.
    fn resonances(&self) -> Vec<(f64, f64)> {
        self.modes
            .iter()
            .map(|mode| (mode.frequency(), mode.damping))
            .collect()
    }

    /// The frequencies the response is computed at.
    pub fn frequencies(&self) -> Vec<f64> {
        sweep(self.from, self.to, &self.resonances())
    }

    /// The displacement shapes the response is a sum of: the modes, then the
    /// terms of those left out.
    fn shapes(&self) -> impl Iterator<Item = &Vec<Vec3>> {
        let modes = self.modes.iter().map(|mode| &mode.shape);
        modes.chain(self.rest.iter().map(|term| &term.shape))
    }

    /// How much of each shape the response has at a frequency (Hz).
    pub fn factors(&self, frequency: f64) -> Vec<Complex> {
        let omega = 2.0 * PI * frequency;
        let drive = self.excitation.drive(omega);
        let modes = self.modes.iter().map(|mode| {
            let natural = mode.eigenvalue.max(0.0).sqrt();
            let stiff = Complex::new(
                mode.eigenvalue - omega * omega,
                2.0 * mode.damping * natural * omega,
            );
            (drive * mode.force).over(stiff)
        });
        let rest = self.rest.iter().map(|term| {
            let part = if term.ahead {
                Complex::new(0.0, 1.0)
            } else {
                Complex::new(1.0, 0.0)
            };
            (drive * part).scaled((omega * omega).powi(term.order as i32))
        });
        modes.chain(rest).collect()
    }

    /// Every node's displacement at a frequency.
    pub fn swing(&self, frequency: f64) -> Swing {
        let factors = self.factors(frequency);
        let count = self.shapes().next().map_or(0, Vec::len);
        let mut out = Swing {
            re: vec![[0.0; 3]; count],
            im: vec![[0.0; 3]; count],
        };
        for (shape, factor) in self.shapes().zip(factors) {
            for (node, u) in shape.iter().enumerate() {
                out.re[node] = v3::add_scaled(out.re[node], *u, factor.re);
                out.im[node] = v3::add_scaled(out.im[node], *u, factor.im);
            }
        }
        out
    }

    /// The acceleration of a displacement at a frequency, a shaken base's own
    /// added.
    fn accelerated(&self, displacement: [Complex; 3], frequency: f64) -> [Complex; 3] {
        let omega = 2.0 * PI * frequency;
        let mut out = displacement.map(|u| u.scaled(-omega * omega));
        if let Some(direction) = self.excitation.base_direction() {
            let base = self.excitation.drive(omega);
            for (value, d) in out.iter_mut().zip(direction) {
                *value += base.scaled(d);
            }
        }
        out
    }

    /// Every shape's displacement at a place of the mesh.
    fn shapes_at(&self, mesh: &Mesh, place: Location) -> Vec<Vec3> {
        let nodes = &mesh.elements[place.element].nodes;
        let weights = element::shape(place.natural);
        self.shapes()
            .map(|shape| {
                nodes
                    .iter()
                    .zip(weights)
                    .fold([0.0; 3], |sum, (node, weight)| {
                        v3::add_scaled(sum, shape[*node], weight)
                    })
            })
            .collect()
    }

    /// A place's swing at every one of `frequencies`, each with the mode
    /// that moves the place the most there (none when no mode is computed).
    pub fn place(
        &self,
        mesh: &Mesh,
        place: Location,
        frequencies: &[f64],
    ) -> Vec<(PlaceSwing, Option<usize>)> {
        let shapes = self.shapes_at(mesh, place);
        frequencies
            .iter()
            .map(|&frequency| {
                let factors = self.factors(frequency);
                let mut displacement = [Complex::default(); 3];
                for (shape, factor) in shapes.iter().zip(&factors) {
                    for (sum, u) in displacement.iter_mut().zip(shape) {
                        *sum += factor.scaled(*u);
                    }
                }
                let share = |mode: usize| factors[mode].size() * v3::norm(shapes[mode]);
                let leading = (0..self.modes.len()).max_by(|a, b| share(*a).total_cmp(&share(*b)));
                (
                    PlaceSwing {
                        displacement,
                        acceleration: self.accelerated(displacement, frequency),
                    },
                    leading,
                )
            })
            .collect()
    }

    /// The largest von Mises stress of the period at every node, at a
    /// frequency, with the stress as it is then.
    pub fn stress_at(
        &self,
        mesh: &Mesh,
        frequency: f64,
    ) -> Result<(Vec<f64>, Vec<SymTensor>), FeaError> {
        let swinging = self.swing(frequency);
        let re = nodal_stress(mesh, &self.elastic, &swinging.re)?;
        let im = nodal_stress(mesh, &self.elastic, &swinging.im)?;
        Ok(re
            .iter()
            .zip(&im)
            .map(|(re, im)| {
                let (a, b) = (von_mises_vector(re), von_mises_vector(im));
                let (size, phase) = swing(dot(&a, &a), dot(&b, &b), dot(&a, &b));
                let mut then = SymTensor::default();
                then.add_scaled(re, phase.cos());
                then.add_scaled(im, -phase.sin());
                (size, then)
            })
            .unzip())
    }

    /// The amplitudes of the displacement and of the acceleration at every
    /// node, at a frequency.
    pub fn amplitudes(&self, frequency: f64) -> (Vec<f64>, Vec<f64>) {
        let swinging = self.swing(frequency);
        swinging
            .re
            .iter()
            .zip(&swinging.im)
            .map(|(re, im)| {
                let u: [Complex; 3] = std::array::from_fn(|k| Complex::new(re[k], im[k]));
                let a = self.accelerated(u, frequency);
                (
                    largest_size(re, im),
                    largest_size(&a.map(|v| v.re), &a.map(|v| v.im)),
                )
            })
            .unzip()
    }

    /// The point of the range with the largest stress; none for a random
    /// vibration.
    pub fn worst(&self) -> Option<&FrequencyPoint> {
        self.points
            .iter()
            .max_by(|a, b| a.stress.value.total_cmp(&b.stress.value))
    }

    /// Works out the range's or the random vibration's fields.
    fn fill(&mut self, mesh: &Mesh, control: &Control) -> Result<(), FeaError> {
        control.report(Stage::Recovery, 0.0);
        let cancel = control.flag();
        let shapes: Vec<&Vec<Vec3>> = self.shapes().collect();
        // Every shape at every node, a node's shapes one after another.
        let columns: Vec<Vec<Vec<NodeShape>>> = on_cores(shapes.len(), |range| {
            shapes[range]
                .iter()
                .map(|shape| {
                    stopped(cancel)?;
                    let stress = nodal_stress(mesh, &self.elastic, shape)?;
                    Ok(stress
                        .iter()
                        .zip(shape.iter())
                        .map(|(s, u)| {
                            let s = von_mises_vector(s);
                            [s[0], s[1], s[2], s[3], s[4], s[5], u[0], u[1], u[2]]
                        })
                        .collect())
                })
                .collect()
        })?;
        let columns: Vec<Vec<NodeShape>> = columns.into_iter().flatten().collect();
        control.check()?;
        control.report(Stage::Recovery, 0.5);
        if matches!(self.excitation, Excitation::Random { .. }) {
            self.random = Some(self.random_fields(&columns, cancel)?);
        } else {
            (self.points, self.envelope) = self.range_fields(&columns, cancel)?;
        }
        control.report(Stage::Recovery, 1.0);
        Ok(())
    }

    /// The largest amplitudes over the range by node, and at each frequency.
    fn range_fields(
        &self,
        columns: &[Vec<NodeShape>],
        cancel: Option<&AtomicBool>,
    ) -> Result<(Vec<FrequencyPoint>, Envelope), FeaError> {
        let frequencies = self.frequencies();
        let factors: Vec<Vec<Complex>> = frequencies.iter().map(|f| self.factors(*f)).collect();
        let nodes = columns.first().map_or(0, Vec::len);
        let found = on_cores(nodes, |range| {
            let mut points: Vec<FrequencyPoint> = frequencies
                .iter()
                .map(|&frequency| FrequencyPoint {
                    frequency,
                    ..FrequencyPoint::default()
                })
                .collect();
            let mut envelope = Envelope::default();
            let mut own: Vec<NodeShape> = vec![[0.0; 9]; columns.len()];
            for node in range {
                if node % 64 == 0 {
                    stopped(cancel)?;
                }
                for (own, column) in own.iter_mut().zip(columns) {
                    *own = column[node];
                }
                let (mut stress, mut at) = (0.0, self.from);
                let (mut displacement, mut acceleration) = (0.0_f64, 0.0_f64);
                for (point, factors) in points.iter_mut().zip(&factors) {
                    let [re, im] = summed(&own, factors);
                    let s = largest_size(&part::<6>(&re, 0), &part::<6>(&im, 0));
                    let (ur, ui) = (part::<3>(&re, 6), part::<3>(&im, 6));
                    let u = largest_size(&ur, &ui);
                    let moving: [Complex; 3] = std::array::from_fn(|k| Complex::new(ur[k], ui[k]));
                    let a = self.accelerated(moving, point.frequency);
                    let a = largest_size(&a.map(|v| v.re), &a.map(|v| v.im));
                    point.stress.take(s, node);
                    point.displacement.take(u, node);
                    point.acceleration.take(a, node);
                    if s > stress {
                        (stress, at) = (s, point.frequency);
                    }
                    displacement = displacement.max(u);
                    acceleration = acceleration.max(a);
                }
                envelope.stress.push(stress);
                envelope.stress_frequency.push(at);
                envelope.displacement.push(displacement);
                envelope.acceleration.push(acceleration);
            }
            Ok((points, envelope))
        })?;
        let mut parts = found.into_iter();
        let (mut points, mut envelope) = parts.next().unwrap_or_default();
        for (own, more) in parts {
            for (point, other) in points.iter_mut().zip(&own) {
                for (mine, theirs) in [
                    (&mut point.stress, other.stress),
                    (&mut point.displacement, other.displacement),
                    (&mut point.acceleration, other.acceleration),
                ] {
                    mine.take(theirs.value, theirs.node);
                }
            }
            envelope.stress.extend(more.stress);
            envelope.stress_frequency.extend(more.stress_frequency);
            envelope.displacement.extend(more.displacement);
            envelope.acceleration.extend(more.acceleration);
        }
        Ok((points, envelope))
    }

    /// The covariance of the shapes' factors under a random vibration
    /// (`∫ Re(q_i q_j*) df`, row by row); with `accelerated` that of their
    /// accelerations, the supports' own as one more.
    fn covariance(&self, accelerated: bool) -> Vec<f64> {
        let count = self.modes.len() + self.rest.len() + usize::from(accelerated);
        let mut breaks = self.frequencies();
        if let Excitation::Random { spectrum, .. } = &self.excitation {
            let inside = |f: &f64| *f > self.from && *f < self.to;
            breaks.extend(spectrum.iter().map(|p| p[0]).filter(inside));
            breaks.sort_by(f64::total_cmp);
        }
        let mut sum = vec![0.0; count * count];
        for pair in breaks.windows(2) {
            let (middle, half) = (0.5 * (pair[0] + pair[1]), 0.5 * (pair[1] - pair[0]));
            if half <= 0.0 {
                continue;
            }
            for (at, weight) in GAUSS5 {
                let frequency = middle + half * at;
                let omega = 2.0 * PI * frequency;
                let mut q = self.factors(frequency);
                if accelerated {
                    for value in &mut q {
                        *value = value.scaled(-omega * omega);
                    }
                    q.push(self.excitation.drive(omega));
                }
                for i in 0..count {
                    let own = q[i].scaled(half * weight);
                    for j in 0..=i {
                        sum[i * count + j] += own.re * q[j].re + own.im * q[j].im;
                    }
                }
            }
        }
        for i in 0..count {
            for j in 0..i {
                sum[j * count + i] = sum[i * count + j];
            }
        }
        sum
    }

    fn random_fields(
        &self,
        columns: &[Vec<NodeShape>],
        cancel: Option<&AtomicBool>,
    ) -> Result<RandomFields, FeaError> {
        let moves = independent(&self.covariance(false), columns.len());
        stopped(cancel)?;
        let shakes = independent(&self.covariance(true), columns.len() + 1);
        let direction = self.excitation.base_direction().unwrap_or_default();
        let nodes = columns.first().map_or(0, Vec::len);
        let found = on_cores(nodes, |range| {
            let mut fields = RandomFields::default();
            let mut own: Vec<NodeShape> = vec![[0.0; 9]; columns.len()];
            for node in range {
                if node % 64 == 0 {
                    stopped(cancel)?;
                }
                for (own, column) in own.iter_mut().zip(columns) {
                    *own = column[node];
                }
                let mut squares = [0.0; 9];
                for weights in &moves {
                    let sum = weighted(&own, weights);
                    for (square, value) in squares.iter_mut().zip(sum) {
                        *square += value * value;
                    }
                }
                let mut shaking = [0.0; 3];
                for weights in &shakes {
                    let sum = weighted(&own, weights);
                    let base = weights[own.len()];
                    for k in 0..3 {
                        shaking[k] += (sum[6 + k] + base * direction[k]).powi(2);
                    }
                }
                fields.stress.push(squares[..6].iter().sum::<f64>().sqrt());
                fields
                    .displacement
                    .push([6, 7, 8].map(|k| squares[k].sqrt()));
                fields.acceleration.push(shaking.map(f64::sqrt));
            }
            Ok(fields)
        })?;
        let mut all = RandomFields::default();
        for own in found {
            all.stress.extend(own.stress);
            all.displacement.extend(own.displacement);
            all.acceleration.extend(own.acceleration);
        }
        Ok(all)
    }

    /// The root mean squares at a place of a random vibration: the
    /// displacement relative to the supports and the acceleration, along X,
    /// Y and Z.
    pub fn random_place(&self, mesh: &Mesh, place: Location) -> [Vec3; 2] {
        let shapes = self.shapes_at(mesh, place);
        let direction = self.excitation.base_direction().unwrap_or_default();
        let mut out = [[0.0; 3]; 2];
        for (sum, accelerated) in out.iter_mut().zip([false, true]) {
            let count = shapes.len() + usize::from(accelerated);
            for weights in independent(&self.covariance(accelerated), count) {
                let mut along = shapes
                    .iter()
                    .zip(&weights)
                    .fold([0.0; 3], |sum, (u, w)| v3::add_scaled(sum, *u, *w));
                if accelerated {
                    along = v3::add_scaled(along, direction, weights[shapes.len()]);
                }
                for (sum, value) in sum.iter_mut().zip(along) {
                    *sum += value * value;
                }
            }
        }
        out.map(|squares| squares.map(f64::sqrt))
    }
}

fn weighted(shapes: &[NodeShape], weights: &[f64]) -> NodeShape {
    let mut sum = [0.0; 9];
    for (shape, weight) in shapes.iter().zip(weights) {
        for k in 0..9 {
            sum[k] += weight * shape[k];
        }
    }
    sum
}

/// A covariance as independent parts: vectors `w` with `Γ = Σ w wᵀ`. Each
/// variable is first measured by its own size, so that none is lost beside a
/// larger one of another unit.
fn independent(covariance: &[f64], n: usize) -> Vec<Vec<f64>> {
    let sizes: Vec<f64> = (0..n)
        .map(|i| covariance[i * n + i].max(0.0).sqrt())
        .collect();
    let mut scaled = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..n {
            let size = sizes[i] * sizes[j];
            if size > 0.0 {
                scaled[i * n + j] = covariance[i * n + j] / size;
            }
        }
    }
    let (values, vectors) = symmetric_eigen(&scaled, n);
    let largest = values.last().copied().unwrap_or(0.0);
    values
        .iter()
        .zip(vectors)
        .filter(|(value, _)| **value > 1e-14 * largest)
        .map(|(value, vector)| {
            let size = value.sqrt();
            vector
                .iter()
                .zip(&sizes)
                .map(|(v, own)| v * own * size)
                .collect()
        })
        .collect()
}
