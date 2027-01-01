// SPDX-License-Identifier: MIT
//! Vibration studies (mitcad#6433): how strongly the study's bodies shake,
//! and how large their stress gets, when its loads swing, when its supports
//! shake, or when they shake at random. The bodies, materials, supports,
//! bonded contacts, point masses and mesh are the study's as a modal study's
//! are; what shakes them, the range and the damping are its own values
//! (`"vibration"` in the file form). The calculation is
//! `mitcad_fea::vibration`, by the bodies' modes.
//!
//! Values are in the units people give them in: accelerations in g, spectral
//! densities in g²/Hz, phases in degrees.

use std::sync::Arc;

use mitcad_fea::store::StoredResults;
use mitcad_fea::vibration::{
    BaseMotion, Excitation, LEAST_DAMPING, MOST_DAMPING, VibrationResults, VibrationSettings,
    VibrationSolution, solve_vibration,
};
use mitcad_fea::{Applied, Control, SolverSettings, StaticProblem, StaticResult, SymTensor};
use serde::{Deserialize, Serialize};

use super::{LoadSpec, STANDARD_GRAVITY, SimulationStudy, StudyKind, SupportSpec};

/// The share of critical damping without a value of the study's own.
pub const DEFAULT_DAMPING: f64 = 0.02;
/// The range without values of the study's own, Hz.
const DEFAULT_RANGE: [f64; 2] = [10.0, 1000.0];
/// The highest frequency taken, Hz.
const MOST_FREQUENCY: f64 = 1e6;
/// The most points of a spectrum.
pub const MAX_SPECTRUM: usize = 200;
/// The modes the size of a solve is estimated with before it.
pub const ESTIMATED_MODES: usize = 20;
/// The name of the one load case a fatigue study sees.
pub const SWING_CASE: &str = "Vibration";

/// What the results leave out, in words.
pub const LIMITS: [&str; 6] = [
    "The bodies behave linearly: twice the shaking gives twice the movement and the stress. Contacts are bonded, and nothing yields, rattles or slides.",
    "The damping is what you give. At a natural frequency the result follows it directly: half the damping doubles the movement and the stress. Measure it, or take the low end of what is usual.",
    "The shaking is steady: each frequency lasts until the movement no longer grows. A quick run through the range, a start or a single shock gives less or something else.",
    "Every support moves together and in the same direction.",
    "The stress is the swinging part only. Add the stress of the steady loads, such as weight and bolts, from a static study.",
    "A stress peak at a sharp inner corner or at the edge of a support is not real. It grows with a finer mesh.",
];

/// What is usual for damping, in words, as shares of critical damping.
pub const USUAL_DAMPING: [(&str, f64, f64); 3] = [
    ("one piece of metal", 0.002, 0.01),
    ("bolted or riveted metal", 0.02, 0.05),
    ("printed or molded plastic", 0.01, 0.04),
];

/// How the size of a shaking is given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    /// g.
    #[default]
    Acceleration,
    /// mm.
    Displacement,
    /// mm/s.
    Speed,
}

/// The phase of a load, by the load's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadPhase {
    pub load: String,
    /// Degrees ahead of a load without a phase.
    pub phase: f64,
}

/// The damping of one mode.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModeDamping {
    /// 1 is the lowest.
    pub mode: usize,
    /// The share of critical damping.
    pub damping: f64,
}

/// What shakes the bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shaking {
    /// The study's loads, each swinging between its size and its opposite.
    Loads {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        phases: Vec<LoadPhase>,
    },
    /// Its supports, all together.
    Supports {
        direction: [f64; 3],
        #[serde(default)]
        motion: Motion,
        /// The amplitude, in the motion's unit.
        size: f64,
    },
    /// Its supports, at random.
    Random {
        direction: [f64; 3],
        /// `[Hz, g²/Hz]` with rising frequencies.
        spectrum: Vec<[f64; 2]>,
    },
}

/// A vibration study's own values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudyVibration {
    pub shaking: Shaking,
    /// The range of frequencies, Hz. A random shaking has its spectrum's.
    pub from: f64,
    pub to: f64,
    /// The share of critical damping of every mode without its own.
    pub damping: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mode_damping: Vec<ModeDamping>,
}

impl Default for StudyVibration {
    fn default() -> Self {
        Self {
            shaking: Shaking::Loads { phases: Vec::new() },
            from: DEFAULT_RANGE[0],
            to: DEFAULT_RANGE[1],
            damping: DEFAULT_DAMPING,
            mode_damping: Vec::new(),
        }
    }
}

impl Shaking {
    /// The supports' direction, of length 1.
    fn direction(&self) -> Option<[f64; 3]> {
        match self {
            Self::Loads { .. } => None,
            Self::Supports { direction, .. } | Self::Random { direction, .. } => {
                let length = direction.iter().map(|d| d * d).sum::<f64>().sqrt();
                (length.is_finite() && length > 1e-12).then(|| direction.map(|d| d / length))
            }
        }
    }

    pub fn is_random(&self) -> bool {
        matches!(self, Self::Random { .. })
    }

    /// The root mean square of a random shaking's own acceleration, g: its
    /// spectrum is straight between its points on logarithmic scales.
    pub fn rms(&self) -> Option<f64> {
        let Self::Random { spectrum, .. } = self else {
            return None;
        };
        let square: f64 = spectrum
            .windows(2)
            .map(|pair| {
                let ([f0, s0], [f1, s1]) = (pair[0], pair[1]);
                let steepness = (s1 / s0).ln() / (f1 / f0).ln() + 1.0;
                if steepness.abs() < 1e-9 {
                    s0 * f0 * (f1 / f0).ln()
                } else {
                    s0 * f0 / steepness * ((f1 / f0).powf(steepness) - 1.0)
                }
            })
            .sum();
        Some(square.sqrt())
    }
}

impl StudyVibration {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The range that is solved, Hz.
    pub fn range(&self) -> [f64; 2] {
        match &self.shaking {
            Shaking::Random { spectrum, .. } if spectrum.len() > 1 => {
                [spectrum[0][0], spectrum[spectrum.len() - 1][0]]
            }
            _ => [self.from, self.to],
        }
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Vibration {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!("{name}: only a vibration study takes a shaking"))
            };
        }
        self.check_values().map_err(|e| format!("{name}: {e}"))
    }

    fn check_values(&self) -> Result<(), String> {
        let refused = |text: &str| Err(text.to_owned());
        let frequency = |f: f64| f.is_finite() && f > 0.0 && f <= MOST_FREQUENCY;
        if !frequency(self.from) || !frequency(self.to) || self.from >= self.to {
            return refused(
                "the frequency range needs a lowest frequency above 0 and below its highest",
            );
        }
        let damping = |value: f64| (LEAST_DAMPING..=MOST_DAMPING).contains(&value);
        if !damping(self.damping) || self.mode_damping.iter().any(|own| !damping(own.damping)) {
            return refused("the damping must be from 0.01 % to 50 % of critical damping");
        }
        for (i, own) in self.mode_damping.iter().enumerate() {
            if own.mode == 0 {
                return refused("the modes are counted from 1");
            }
            if self.mode_damping[..i].iter().any(|m| m.mode == own.mode) {
                return Err(format!("mode {} has two dampings", own.mode));
            }
        }
        if !matches!(self.shaking, Shaking::Loads { .. }) && self.shaking.direction().is_none() {
            return refused("the shaking needs a direction");
        }
        match &self.shaking {
            Shaking::Loads { phases } => {
                for (i, own) in phases.iter().enumerate() {
                    if !own.phase.is_finite() {
                        return Err(format!("load {}: its phase must be a number", own.load));
                    }
                    if phases[..i].iter().any(|p| p.load == own.load) {
                        return Err(format!("load {} has two phases", own.load));
                    }
                }
            }
            Shaking::Supports { size, .. } => {
                if !(size.is_finite() && *size > 0.0) {
                    return refused("the size of the shaking must be above 0");
                }
            }
            Shaking::Random { spectrum, .. } => {
                if spectrum.len() < 2 {
                    return refused("the spectrum needs two points or more");
                }
                if spectrum.len() > MAX_SPECTRUM {
                    return Err(format!("a spectrum has at most {MAX_SPECTRUM} points"));
                }
                if spectrum.windows(2).any(|pair| pair[0][0] >= pair[1][0]) {
                    return refused("the spectrum's frequencies must rise from point to point");
                }
                if spectrum
                    .iter()
                    .any(|[f, density]| !frequency(*f) || !(density.is_finite() && *density > 0.0))
                {
                    return refused("the spectrum's frequencies and densities must be above 0");
                }
            }
        }
        Ok(())
    }

    /// Gives the phases of renamed loads their loads' new names; those of
    /// deleted ones go. `renamed` gives a load's name now, none when it is
    /// gone.
    pub fn follow_loads(&mut self, renamed: impl Fn(&str) -> Option<String>) {
        if let Shaking::Loads { phases } = &mut self.shaking {
            phases.retain_mut(|own| match renamed(&own.load) {
                Some(name) => {
                    own.load = name;
                    true
                }
                None => false,
            });
        }
    }

    /// The solver's settings; `loads` are the problem's loads by name.
    fn settings(&self, loads: &[&str]) -> VibrationSettings {
        let direction = self.shaking.direction().unwrap_or_default();
        let excitation = match &self.shaking {
            Shaking::Loads { phases } => Excitation::Loads {
                phases: loads
                    .iter()
                    .map(|name| {
                        let own = phases.iter().find(|p| p.load == *name);
                        own.map_or(0.0, |p| p.phase.to_radians())
                    })
                    .collect(),
            },
            Shaking::Supports { motion, size, .. } => Excitation::Base {
                direction,
                motion: match motion {
                    Motion::Acceleration => BaseMotion::Acceleration,
                    Motion::Displacement => BaseMotion::Displacement,
                    Motion::Speed => BaseMotion::Speed,
                },
                size: match motion {
                    Motion::Acceleration => size * STANDARD_GRAVITY,
                    Motion::Displacement | Motion::Speed => *size,
                },
            },
            Shaking::Random { spectrum, .. } => Excitation::Random {
                direction,
                spectrum: spectrum
                    .iter()
                    .map(|[f, density]| [*f, density * STANDARD_GRAVITY * STANDARD_GRAVITY])
                    .collect(),
            },
        };
        let [from, to] = self.range();
        VibrationSettings {
            excitation,
            from,
            to,
            damping: self.damping,
            mode_damping: self
                .mode_damping
                .iter()
                .map(|own| (own.mode - 1, own.damping))
                .collect(),
        }
    }
}

/// Whether a load can swing: a force, a pressure or a moment. What pulls on
/// the bodies' mass, a liquid, a turning propeller and a steady flight do not.
fn swings(load: &LoadSpec) -> bool {
    match load {
        LoadSpec::Force { .. }
        | LoadSpec::Moment { .. }
        | LoadSpec::Remote { .. }
        | LoadSpec::Bearing { .. } => true,
        LoadSpec::Pressure { liquid, .. } => liquid.is_none(),
        LoadSpec::Gravity { .. }
        | LoadSpec::Rotation { .. }
        | LoadSpec::Propeller { .. }
        | LoadSpec::Aircraft { .. }
        | LoadSpec::PointMass { .. } => false,
    }
}

/// What keeps a vibration study from being solved besides its bodies and
/// entities, in words.
pub fn problems(study: &SimulationStudy) -> Vec<String> {
    let mut problems = Vec::new();
    if study.supports.is_empty() {
        problems.push("the study has no supports".to_owned());
    }
    let Shaking::Loads { phases } = &study.vibration.shaking else {
        return problems;
    };
    for load in &study.loads {
        if !swings(&load.kind) && !matches!(load.kind, LoadSpec::PointMass { .. }) {
            problems.push(format!(
                "load {}: gravity, rotation, a liquid and a propeller's load are steady and do not swing; delete it here and calculate it in a static study",
                load.name
            ));
        }
    }
    if !study.loads.iter().any(|load| swings(&load.kind)) {
        problems.push(
            "the study has no load that swings; add a force, a pressure or a moment, or let the supports shake"
                .to_owned(),
        );
    }
    for own in phases {
        if !study.loads.iter().any(|load| load.name == own.load) {
            problems.push(format!(
                "a phase is given for load {}, which is gone",
                own.load
            ));
        }
    }
    problems
}

/// What the study's check says besides its problems, in words: what of the
/// study's set-up a vibration does not use.
pub fn notes(study: &SimulationStudy) -> Vec<String> {
    if study.kind != StudyKind::Vibration {
        return Vec::new();
    }
    let mut notes = Vec::new();
    if !matches!(study.vibration.shaking, Shaking::Loads { .. }) {
        let unused: Vec<&str> = study
            .loads
            .iter()
            .filter(|load| !matches!(load.kind, LoadSpec::PointMass { .. }))
            .map(|load| load.name.as_str())
            .collect();
        if !unused.is_empty() {
            notes.push(format!(
                "the supports shake the bodies, so these loads are not used: {}",
                unused.join(", ")
            ));
        }
    } else if !study.load_cases.is_empty() {
        notes.push("the load cases are not used: every load swings at the same time".to_owned());
    }
    let moved = study.supports.iter().filter(|support| {
        matches!(&support.kind, SupportSpec::Displacement { x, y, z, .. }
            if [x, y, z].iter().any(|v| v.is_some_and(|v| v != 0.0)))
    });
    for support in moved {
        notes.push(format!(
            "support {}: its displacement is steady and is taken as zero",
            support.name
        ));
    }
    notes
}

/// Solves a vibration study's problem.
pub fn solve(
    study: &SimulationStudy,
    problem: &StaticProblem,
    settings: &SolverSettings,
    control: &Control,
) -> Result<VibrationSolution, String> {
    let shakes_supports = !matches!(study.vibration.shaking, Shaking::Loads { .. });
    let names: Vec<&str> = problem
        .loads
        .iter()
        .map(|load| load.name.as_str())
        .collect();
    let own = study.vibration.settings(&names);
    let solved = if shakes_supports {
        // The loads wait for another shaking; the point masses are the
        // bodies' own.
        let mut shaken = problem.clone();
        shaken
            .loads
            .retain(|load| matches!(load.kind, mitcad_fea::LoadKind::PointMass { .. }));
        shaken.load_cases.clear();
        solve_vibration(&shaken, &own, settings, control)
    } else {
        solve_vibration(problem, &own, settings, control)
    };
    solved.map_err(|e| e.to_string())
}

/// The vibration of stored results.
fn vibration_of(results: &StoredResults) -> Result<&VibrationResults, String> {
    results
        .vibration
        .as_ref()
        .ok_or_else(|| "the results are not of a vibration study".to_owned())
}

/// The frequency a vibration's stress is told at when none is given: that of
/// the largest one.
pub fn worst_frequency(results: &VibrationResults) -> f64 {
    results.worst().map_or(results.to, |point| point.frequency)
}

/// A vibration's stress at one frequency as the one load case of a static
/// study, for a fatigue study that reverses it: at every node the stress of
/// the moment of the period its von Mises stress is the largest at, so the
/// largest swing of every place is in it, though they do not come together.
pub fn swinging_case(
    results: &StoredResults,
    frequency: Option<f64>,
) -> Result<Arc<StoredResults>, String> {
    let vibration = vibration_of(results)?;
    let frequency = frequency.unwrap_or_else(|| worst_frequency(vibration));
    let mesh = &results.mesh;
    let (_, stress) = vibration
        .stress_at(mesh, frequency)
        .map_err(|e| e.to_string())?;
    let mut solution = results.solution.clone();
    solution.cases = vec![StaticResult {
        load_case: SWING_CASE.to_owned(),
        displacement: vibration.swing(frequency).re,
        strain: vec![[SymTensor::default(); 10]; mesh.elements.len()],
        stress: mesh
            .elements
            .iter()
            .map(|element| element.nodes.map(|node| stress[node]))
            .collect(),
        reactions: Vec::new(),
        iterations: 0,
        applied: Applied::default(),
    }];
    Ok(Arc::new(StoredResults {
        key: results.key.clone(),
        mesh: mesh.clone(),
        bodies: results.bodies.clone(),
        mesh_info: results.mesh_info.clone(),
        solution,
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    }))
}
