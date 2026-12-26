// SPDX-License-Identifier: MIT
//! How long an impact has to be solved for, and how long that takes on this
//! computer.
//!
//! **The time solved.** Two things happen in an impact: what is struck gives
//! way until the motion is spent, and waves and bending run through the
//! body. The first is estimated by a corner (or a ball) pressed in at a
//! constant pressure, three times the yield stress as in a hardness test,
//! which takes up all the energy of motion; the second by the time a wave
//! takes along the body, longer for a thin one, which bends. Neither is a
//! result: the time is only to be long enough, a solve ends by itself when
//! the impact is over, and it says so when the time was too short.
//!
//! **The clock.** The steps follow from the smallest element, and the time
//! an element takes is measured once on the computer, by moving a small
//! block.

use std::sync::OnceLock;
use std::time::Instant;

use super::ImpactProblem;
use super::blocks::{Nodal, Phase, Team, blocks};
use super::integrate::Setup;
use super::linear::{Linear, PIECES};
use super::material::{BodyLaw, Law};
use crate::error::FeaError;
use crate::material::Material;
use crate::mesh::{Mesh, Tet10};

/// Elements for each thread at least: below it the threads wait more than
/// they work.
const LEAST_PER_THREAD: usize = 4096;
/// What contact, energies and the kept moments add to the elements' time.
const BESIDES_ELEMENTS: f64 = 1.2;
/// The step shrinks as elements are squashed.
const MORE_STEPS: f64 = 1.1;
/// The smallest element's step beside that of one of the mean size.
const SMALLEST_SHARE: f64 = 0.35;
/// A badly shaped element's step beside a regular one's of its size.
const BADLY_SHAPED: f64 = 0.6;

/// What a solve will be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// The time it solves for, at most.
    pub end: f64,
    /// Its step at the start.
    pub step: f64,
    pub steps: f64,
    /// The linear elements it moves.
    pub elements: f64,
    /// How long it takes at most, in seconds of the clock.
    pub seconds: f64,
}

/// What the time solved is found from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// The mass that is stopped: the bodies', or the ball's.
    pub mass: f64,
    /// Its speed.
    pub speed: f64,
    /// The ball's radius; none for a fall on the floor.
    pub ball: Option<f64>,
    /// The bodies' volume, outside and the diagonal of the box around them.
    pub volume: f64,
    pub area: f64,
    pub diagonal: f64,
}

/// A body's stiffness, density and yield strength, as far as given.
fn constants(material: &Material) -> Option<(f64, f64, Option<f64>)> {
    let youngs = material.youngs_modulus.filter(|e| *e > 0.0)?;
    let density = material.density.filter(|d| *d > 0.0)?;
    Some((
        youngs,
        density,
        material.yield_strength.filter(|y| *y > 0.0),
    ))
}

/// The time waves and bending take through the bodies.
fn ringing<'a>(impact: &Impact, materials: impl Iterator<Item = &'a Material>) -> f64 {
    let slowest = materials
        .filter_map(constants)
        .map(|(youngs, density, _)| (youngs / density).sqrt())
        .fold(f64::INFINITY, f64::min);
    let thickness = 2.0 * impact.volume / impact.area;
    let slender = (impact.diagonal / thickness).max(1.0).sqrt();
    let time = 4.0 * impact.diagonal / slowest * slender;
    if time.is_finite() { time } else { 0.0 }
}

/// How long after the last touch the bodies are still watched.
pub(super) fn settling<'a>(impact: &Impact, materials: impl Iterator<Item = &'a Material>) -> f64 {
    ringing(impact, materials)
}

/// The time to solve for: none when nothing moves.
pub fn automatic_end<'a>(
    impact: &Impact,
    materials: impl Iterator<Item = &'a Material> + Clone,
) -> Option<f64> {
    if !(impact.speed > 0.0 && impact.mass > 0.0) {
        return None;
    }
    let pressure = materials
        .clone()
        .filter_map(constants)
        .map(|(youngs, _, yields)| yields.map_or(0.1 * youngs, |y| (3.0 * y).min(0.1 * youngs)))
        .fold(f64::INFINITY, f64::min);
    let energy = 0.5 * impact.mass * impact.speed * impact.speed;
    let depth = match impact.ball {
        // A ball's print has the area 2π r δ.
        Some(radius) => (energy / (std::f64::consts::PI * radius * pressure)).sqrt(),
        // A cube's corner cut δ deep has the area (3 √3 / 2) δ².
        None => (3.0 * energy / (1.5 * 3.0_f64.sqrt() * pressure)).cbrt(),
    };
    let pressing = 1.5 * depth / impact.speed;
    let end = 3.0 * pressing + ringing(impact, materials);
    (end.is_finite() && end > 0.0).then_some(end)
}

/// The step the elements allow in a mesh of `elements` quadratic
/// tetrahedra over `volume` of `material`, about: before there is a mesh.
/// `smallest` is the side of the smallest one, when it is known.
pub fn expected_step(
    volume: f64,
    elements: f64,
    smallest: Option<f64>,
    material: &Material,
) -> Option<f64> {
    let law = Law::of(material, &BodyLaw::default()).ok()?;
    let density = material.density.filter(|d| *d > 0.0)?;
    // The edge of a regular tetrahedron of the mean volume.
    let edge = (6.0 * 2.0_f64.sqrt() * volume / (PIECES as f64 * elements)).cbrt();
    // A piece has half the sides of its element, some a worse shape.
    let own = smallest.map_or(f64::INFINITY, |side| BADLY_SHAPED * 0.5 * side);
    let edge = (SMALLEST_SHARE * edge).min(own);
    let step = edge * (density / (2.0 * 3.0 * law.bulk)).sqrt();
    (step.is_finite() && step > 0.0).then_some(step)
}

/// The threads this computer has.
fn available() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// The threads a solve of `elements` linear elements takes.
pub(super) fn threads_for(elements: usize) -> usize {
    (elements / LEAST_PER_THREAD).clamp(1, available())
}

/// A block of `n`³ cells of six tetrahedra, for [`pace`].
fn sample(n: usize) -> (Mesh, Linear) {
    let index = |i: usize, j: usize, k: usize| (i + (n + 1) * (j + (n + 1) * k)) as u32;
    let mut nodes = Vec::new();
    for k in 0..=n {
        for j in 0..=n {
            for i in 0..=n {
                nodes.push([i as f64, j as f64, k as f64]);
            }
        }
    }
    let mut tets = Vec::new();
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let c = |a: usize, b: usize, c: usize| index(i + a, j + b, k + c);
                let (low, high) = (c(0, 0, 0), c(1, 1, 1));
                // Around the cell's diagonal, all the same way.
                let ring = [
                    c(1, 0, 0),
                    c(1, 1, 0),
                    c(0, 1, 0),
                    c(0, 1, 1),
                    c(0, 0, 1),
                    c(1, 0, 1),
                ];
                for m in 0..6 {
                    tets.push([low, ring[m], ring[(m + 1) % 6], high]);
                }
            }
        }
    }
    // The blocks read only the elements' bodies of the mesh.
    let element = Tet10 {
        nodes: [0; 10],
        body: 0,
    };
    let mesh = Mesh {
        elements: vec![element; tets.len().div_ceil(PIECES)],
        ..Mesh::default()
    };
    (
        mesh,
        Linear {
            nodes,
            tets,
            straightened: 0,
        },
    )
}

/// The seconds one element takes for one step with every thread of this
/// computer, measured once.
fn pace() -> f64 {
    static PACE: OnceLock<f64> = OnceLock::new();
    /// What stands in when the measure fails.
    const USUAL: f64 = 5e-8;
    *PACE.get_or_init(|| measure().filter(|p| *p > 0.0).unwrap_or(USUAL))
}

fn measure() -> Option<f64> {
    const STEPS: usize = 4;
    let (mesh, linear) = sample(20);
    let material = Material {
        youngs_modulus: Some(1.0),
        poisson_ratio: Some(0.3),
        ..Material::default()
    };
    let law = Law::of(&material, &BodyLaw::default()).ok()?;
    let count = linear.tets.len();
    let quarters = vec![1.0 / 24.0; count];
    let parts = blocks(&mesh, &linear, vec![law], &quarters);
    Team::with(parts, available(), |team| {
        let mut nodal = Nodal {
            moved: linear
                .nodes
                .iter()
                .map(|p| [1e-6 * p[1], 1e-6 * p[2], 0.0])
                .collect(),
            swelling: vec![0.0; linear.nodes.len()],
            place: linear.nodes.clone(),
            step: 1e-3,
            record: false,
        };
        let mut started = Instant::now();
        for step in 0..=STEPS {
            // The first step fetches the memory.
            if step == 1 {
                started = Instant::now();
            }
            nodal = team.run(Phase::Strain, nodal).ok()?;
            nodal = team.run(Phase::Stress, nodal).ok()?;
        }
        Some(started.elapsed().as_secs_f64() / (STEPS * count) as f64)
    })
}

/// How long `steps` steps of `elements` linear elements take on this
/// computer, in seconds.
pub fn solve_seconds(elements: f64, steps: f64) -> f64 {
    let threads = threads_for(elements as usize);
    // Fewer threads on a small mesh.
    let pace = pace() * available() as f64 / threads as f64;
    BESIDES_ELEMENTS * MORE_STEPS * pace * elements * steps
}

/// What solving `problem` will be, on its own mesh.
pub fn estimate_impact(problem: &ImpactProblem) -> Result<Estimate, FeaError> {
    Ok(Setup::of(problem)?.estimate(problem))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steel() -> Material {
        Material {
            name: "Steel".to_owned(),
            youngs_modulus: Some(200_000.0),
            poisson_ratio: Some(0.3),
            density: Some(7.85e-9),
            yield_strength: Some(250.0),
        }
    }

    #[test]
    fn a_dropped_cube_is_watched_for_milliseconds() {
        // 100 mm of steel from one meter.
        let cube = Impact {
            mass: 7.85e-3,
            speed: 4429.0,
            ball: None,
            volume: 1e6,
            area: 6e4,
            diagonal: 173.0,
        };
        let material = steel();
        let end = automatic_end(&cube, [&material].into_iter()).expect("it moves");
        assert!((1e-3..2e-2).contains(&end), "{end}");
        let still = Impact { speed: 0.0, ..cube };
        assert_eq!(automatic_end(&still, [&material].into_iter()), None);
        // Thin things bend and take longer.
        let thin = Impact { area: 6e5, ..cube };
        let longer = automatic_end(&thin, [&material].into_iter()).expect("it moves");
        assert!(longer > end);
    }

    #[test]
    fn the_sample_fills_its_block() {
        let (_, linear) = sample(3);
        let six: f64 = (0..linear.tets.len())
            .map(|i| linear.six_volumes(i, &linear.nodes))
            .sum();
        assert!((six - 6.0 * 27.0).abs() < 1e-9);
        assert!((0..linear.tets.len()).all(|i| linear.six_volumes(i, &linear.nodes) > 0.0));
    }

    #[test]
    fn a_small_element_shortens_the_step() {
        let material = steel();
        let even = expected_step(1e6, 1e4, None, &material).expect("a step");
        assert!((1e-8..1e-5).contains(&even), "{even}");
        let fine = expected_step(1e6, 1e4, Some(0.1), &material).expect("a step");
        assert!(fine < 0.1 * even, "{fine} of {even}");
        let coarse = expected_step(1e6, 1e4, Some(100.0), &material);
        assert_eq!(coarse, Some(even));
    }

    #[test]
    fn more_work_takes_longer() {
        let little = solve_seconds(1e5, 1e3);
        assert!(little > 0.0);
        assert!((solve_seconds(1e5, 2e3) / little - 2.0).abs() < 1e-9);
    }
}
