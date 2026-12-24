// SPDX-License-Identifier: MIT
//! Mesh convergence (mitcad#1335 section 7.5, mitcad#3283): solve, refine
//! the mesh (everywhere, or where the Zienkiewicz–Zhu estimate finds the
//! error large, [`crate::estimate`]), solve again, until the watched
//! result changes less than a set share between two solves or the number
//! of solves runs out. Every solve is a step of the history (its mesh,
//! the watched value, its change, the estimated error).
//!
//! The meshing stays the caller's: [`converge`] asks it for a new problem
//! with the size each element of the previous mesh should have, so the
//! study meshes again with those sizes as local sizes (the mesher's size
//! field), and the tests build finer structured meshes.
//!
//! A result has settled only when the mesh became finer where it is read
//! (mitcad#sim-mend-mesh): with [`Refinement::Global`] the elements round
//! the largest stress must have become smaller by about the factor, since a
//! mesh that stays as it was there changes nothing and says nothing. How
//! much more a value would change if the refinement went on is estimated
//! from its last two changes ([`Convergence::left`]).
//!
//! Every load case is watched: the study settles when each case's value
//! has, and the history is that of the case that changed most in the last
//! refinement. When a refined mesh cannot be made or solved (it needs more
//! memory than the solver may use), the results are the last solve's and
//! [`Convergence::stopped`] says why.
//!
//! A stress peak at a singularity (a re-entrant corner, a point load, the
//! sharp edge of a support) does not converge: it keeps rising as the mesh
//! is refined. When the watched value has risen in each of the last two
//! refinements without its change shrinking clearly, the history says so
//! ([`Convergence::rising`]) and the results should be read away from the
//! peak.

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::{StaticSolution, ThermalStrain, solve_static, solve_static_with_temperature};
use crate::control::Control;
use crate::error::FeaError;
use crate::estimate::{combined, element_sizes, refined_sizes, zz_estimate_heated};
use crate::mesh::Mesh;
use crate::probe::{locate, values_at};
use crate::setup::StaticProblem;
use crate::solver::SolverSettings;

/// Where the mesh is refined between solves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Refinement {
    /// Every element smaller by the same factor.
    #[default]
    Global,
    /// The elements whose estimated error is large, by how large.
    Local,
}

/// The result whose change decides convergence, in every load case.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Watched {
    /// The largest von Mises stress (averaged at the nodes).
    #[default]
    MaxVonMises,
    /// The largest displacement.
    MaxDisplacement,
    /// The von Mises stress of the element's own field at a point.
    Probe(Vec3),
}

/// How convergence runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvergenceSettings {
    /// Where to refine.
    pub refinement: Refinement,
    /// What to watch.
    pub watched: Watched,
    /// The watched value has settled when it changes less than this share
    /// between two solves (proposed 2 %).
    pub tolerance: f64,
    /// The most solves, the first one included.
    pub max_solves: usize,
    /// Global refinement: each size times this (0.7 gives about three
    /// times the elements).
    pub global_factor: f64,
}

impl Default for ConvergenceSettings {
    fn default() -> Self {
        Self {
            refinement: Refinement::Global,
            watched: Watched::MaxVonMises,
            tolerance: 0.02,
            max_solves: 5,
            global_factor: 0.7,
        }
    }
}

/// What the caller's mesher is asked for after a solve.
#[derive(Debug)]
pub struct Refine<'a> {
    /// The refinement's number (1 for the first).
    pub step: usize,
    /// The problem just solved.
    pub problem: &'a StaticProblem,
    /// The size each of its elements should have in the new mesh (in its
    /// elements' order; never larger than the element is).
    pub sizes: Vec<f64>,
}

/// A problem with the temperatures its bodies expand by (a thermal stress
/// study's; none: a static one).
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub problem: StaticProblem,
    pub thermal: Option<ThermalStrain>,
}

/// One solve of the history, of the load case it is given for
/// ([`Convergence::case`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ConvergenceStep {
    /// The mesh's nodes.
    pub nodes: usize,
    /// The mesh's elements.
    pub elements: usize,
    /// The equations solved.
    pub dofs: usize,
    /// The watched value.
    pub value: f64,
    /// Its relative change from the solve before (none for the first).
    pub change: Option<f64>,
    /// The size of the elements round the place the value was read in the
    /// solve before, against theirs then (0.7 when every element became
    /// smaller by that); none for the first and for a displacement.
    pub refined: Option<f64>,
    /// The estimated relative error in the energy norm, of every load case
    /// together. The error of the energy, not of a stress peak.
    pub error: f64,
}

/// A converged (or stopped) analysis with its history.
#[derive(Clone, Debug)]
pub struct Convergence {
    /// Every solve in order.
    pub steps: Vec<ConvergenceStep>,
    /// The load case of the history: the one that changed most in the last
    /// refinement.
    pub case: usize,
    /// Whether the watched value of every load case settled within the
    /// tolerance.
    pub converged: bool,
    /// Whether the watched value of a load case kept rising: a
    /// singularity, whose peak does not converge.
    pub rising: bool,
    /// About how much more the history's value would change if every
    /// element went on becoming smaller, against the value; none when its
    /// last three values do not tell.
    pub left: Option<f64>,
    /// Why no finer mesh could be made or solved, when that ended it.
    pub stopped: Option<FeaError>,
    /// The last solve's problem (its mesh).
    pub problem: StaticProblem,
    /// The last solve's temperatures, of a thermal stress analysis.
    pub thermal: Option<ThermalStrain>,
    /// The last solve's results.
    pub solution: StaticSolution,
}

/// A value below this share of the largest load case's, or a stress below
/// this share of Young's modulus times a thousandth, is rounding or next to
/// it: its change counts against that much.
const LEAST_SHARE: f64 = 1e-6;

/// A watched value of a load case and the place it was read at (none for a
/// displacement, which depends on the whole mesh).
#[derive(Clone, Copy, Debug)]
struct Reading {
    value: f64,
    at: Option<Vec3>,
}

/// The watched value of every load case; `Err` when a probe point lies
/// outside the mesh.
fn readings(
    problem: &StaticProblem,
    solution: &StaticSolution,
    watched: Watched,
) -> Result<Vec<Reading>, FeaError> {
    let mesh = &problem.mesh;
    let probe = match watched {
        Watched::Probe(point) => Some((
            point,
            locate(mesh, point).ok_or_else(|| {
                FeaError::Setup("the convergence probe lies outside the mesh".to_string())
            })?,
        )),
        _ => None,
    };
    Ok(solution
        .cases
        .iter()
        .map(|result| match probe {
            Some((point, location)) => Reading {
                value: values_at(mesh, result, location).stress.von_mises(),
                at: Some(point),
            },
            None if watched == Watched::MaxDisplacement => Reading {
                value: result.max_displacement().1,
                at: None,
            },
            None => {
                let (node, value) = result.max_von_mises(mesh);
                Reading {
                    value,
                    at: mesh.nodes.get(node).copied(),
                }
            }
        })
        .collect())
}

/// The elements round a place: the mean size of those whose middle lies
/// within `reach` of it, the nearest one at least.
#[derive(Clone, Copy, Debug)]
struct Round {
    place: Vec3,
    reach: f64,
    size: f64,
}

/// The elements of a mesh (`sizes`: each one's) round `place`, within
/// `reach` or, when none is given, twice the nearest element's size.
fn round(mesh: &Mesh, sizes: &[f64], place: Vec3, reach: Option<f64>) -> Option<Round> {
    let far: Vec<f64> = mesh
        .elements
        .iter()
        .map(|tet| {
            let mut middle = [0.0; 3];
            for k in 0..4 {
                middle = v3::add_scaled(middle, mesh.nodes[tet.nodes[k]], 0.25);
            }
            v3::distance(middle, place)
        })
        .collect();
    let (nearest, distance) = far
        .iter()
        .copied()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let reach = reach.unwrap_or(2.0 * sizes.get(nearest)?).max(distance);
    let (sum, count) = far
        .iter()
        .zip(sizes)
        .filter(|(d, _)| **d <= reach)
        .fold((0.0, 0.0), |(sum, count), (_, size)| {
            (sum + size, count + 1.0)
        });
    Some(Round {
        place,
        reach,
        size: sum / count,
    })
}

/// One solve as it was, every load case's value in it.
#[derive(Clone, Debug)]
struct Solve {
    nodes: usize,
    elements: usize,
    dofs: usize,
    error: f64,
    values: Vec<f64>,
    changes: Vec<f64>,
    refined: Vec<Option<f64>>,
}

/// Solves `first`, refines through `remesh` and solves again until the
/// watched value settles or `settings.max_solves` solves have run.
pub fn converge(
    first: StaticProblem,
    remesh: &mut dyn FnMut(Refine<'_>) -> Result<StaticProblem, FeaError>,
    solver: &SolverSettings,
    settings: &ConvergenceSettings,
    control: &Control,
) -> Result<Convergence, FeaError> {
    let still = |problem: StaticProblem| Model {
        problem,
        thermal: None,
    };
    converge_model(
        still(first),
        &mut |refine: Refine<'_>| remesh(refine).map(still),
        solver,
        settings,
        control,
    )
}

/// [`converge`] for a problem whose bodies may be heated: `remesh` gives
/// the temperatures on the new mesh with the problem.
pub fn converge_model(
    first: Model,
    remesh: &mut dyn FnMut(Refine<'_>) -> Result<Model, FeaError>,
    solver: &SolverSettings,
    settings: &ConvergenceSettings,
    control: &Control,
) -> Result<Convergence, FeaError> {
    let factor = settings.global_factor.clamp(0.25, 0.95);
    let global = settings.refinement == Refinement::Global;
    let mut solves: Vec<Solve> = Vec::new();
    // The mesh round each load case's place in the solve before.
    let mut before: Vec<Option<Round>> = Vec::new();
    let mut next = first;
    let mut kept: Option<(Model, StaticSolution)> = None;
    loop {
        control.check()?;
        let model = next;
        let attempt = solve(&model, solver, control).and_then(|solution| {
            let read = readings(&model.problem, &solution, settings.watched)?;
            let mut estimates = Vec::with_capacity(solution.cases.len());
            for result in &solution.cases {
                estimates.push(zz_estimate_heated(
                    &model.problem,
                    result,
                    model.thermal.as_ref(),
                )?);
            }
            Ok((solution, read, combined(estimates)))
        });
        let (solution, read, estimate) = match attempt {
            Ok(solved) => solved,
            Err(error) => return stopped(solves, kept, error, settings),
        };
        let mesh = &model.problem.mesh;
        let sizes = element_sizes(mesh);
        let values: Vec<f64> = read.iter().map(|r| r.value).collect();
        let least = least_value(&model.problem, &values, settings.watched);
        solves.push(Solve {
            nodes: mesh.nodes.len(),
            elements: mesh.elements.len(),
            dofs: solution.dofs,
            error: estimate.as_ref().map_or(0.0, |e| e.relative),
            changes: solves.last().map_or_else(Vec::new, |last| {
                values
                    .iter()
                    .zip(&last.values)
                    .map(|(now, then)| {
                        let scale = now.abs().max(then.abs()).max(least);
                        if scale > 0.0 {
                            (now - then).abs() / scale
                        } else {
                            0.0
                        }
                    })
                    .collect()
            }),
            refined: before
                .iter()
                .map(|then| {
                    let then = (*then)?;
                    let now = round(mesh, &sizes, then.place, Some(then.reach))?;
                    Some(now.size / then.size)
                })
                .collect(),
            values,
        });
        let converged = settled(&solves, settings, factor);
        if converged || solves.len() >= settings.max_solves.max(1) {
            return Ok(finished(solves, converged, None, model, solution, settings));
        }
        before = read
            .iter()
            .map(|r| r.at.filter(|_| global))
            .map(|at| round(mesh, &sizes, at?, None))
            .collect();
        let wanted = match &estimate {
            // Half the error each step.
            Some(estimate) if !global => refined_sizes(mesh, estimate, 0.5 * estimate.relative),
            _ => sizes.iter().map(|h| h * factor).collect(),
        };
        let made = remesh(Refine {
            step: solves.len(),
            problem: &model.problem,
            sizes: wanted,
        });
        kept = Some((model, solution));
        next = match made {
            Ok(made) => made,
            Err(error) => return stopped(solves, kept, error, settings),
        };
    }
}

fn solve(
    model: &Model,
    solver: &SolverSettings,
    control: &Control,
) -> Result<StaticSolution, FeaError> {
    match &model.thermal {
        Some(thermal) => solve_static_with_temperature(&model.problem, thermal, solver, control),
        None => solve_static(&model.problem, solver, control),
    }
}

/// What a change of the watched values counts against at least.
fn least_value(problem: &StaticProblem, values: &[f64], watched: Watched) -> f64 {
    let largest = values.iter().fold(0.0, |most: f64, v| most.max(v.abs()));
    let rounding = match watched {
        Watched::MaxDisplacement => 0.0,
        Watched::MaxVonMises | Watched::Probe(_) => {
            problem
                .materials
                .iter()
                .filter_map(|m| m.youngs_modulus)
                .fold(0.0, f64::max)
                * 1e-3
        }
    };
    LEAST_SHARE * largest.max(rounding)
}

/// Whether every load case's value changed within the tolerance in the last
/// refinement, on a mesh that became finer where it was read: by the root
/// of the factor at least, which irregular elements keep to.
fn settled(solves: &[Solve], settings: &ConvergenceSettings, factor: f64) -> bool {
    let [.., _, last] = solves else {
        return false;
    };
    last.changes.iter().all(|c| *c <= settings.tolerance)
        && last
            .refined
            .iter()
            .flatten()
            .all(|refined| *refined <= factor.sqrt())
}

/// The results of the last mesh that was solved, when `error` kept a finer
/// one from being made or solved; the error itself when there is none or
/// the analysis was cancelled.
fn stopped(
    solves: Vec<Solve>,
    kept: Option<(Model, StaticSolution)>,
    error: FeaError,
    settings: &ConvergenceSettings,
) -> Result<Convergence, FeaError> {
    match kept {
        Some((model, solution)) if error != FeaError::Cancelled => Ok(finished(
            solves,
            false,
            Some(error),
            model,
            solution,
            settings,
        )),
        _ => Err(error),
    }
}

fn finished(
    solves: Vec<Solve>,
    converged: bool,
    stopped: Option<FeaError>,
    model: Model,
    solution: StaticSolution,
    settings: &ConvergenceSettings,
) -> Convergence {
    let values_of = |case: usize| -> Vec<f64> {
        solves
            .iter()
            .filter_map(|s| s.values.get(case).copied())
            .collect()
    };
    let cases = solution.cases.len();
    let rising = (0..cases).any(|case| rising(&values_of(case), settings.tolerance));
    // The case that changed most, the larger value of two alike.
    let weight = |case: usize| {
        let last = solves.last();
        let of = |list: Option<&Vec<f64>>| list.and_then(|l| l.get(case)).copied().unwrap_or(0.0);
        (of(last.map(|s| &s.changes)), of(last.map(|s| &s.values)))
    };
    let case = (1..cases).fold(0, |best, case| {
        let (a, b) = (weight(case), weight(best));
        if a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).is_gt() {
            case
        } else {
            best
        }
    });
    let left = (settings.refinement == Refinement::Global)
        .then(|| left(&values_of(case)))
        .flatten();
    let steps = solves
        .iter()
        .map(|s| ConvergenceStep {
            nodes: s.nodes,
            elements: s.elements,
            dofs: s.dofs,
            value: s.values.get(case).copied().unwrap_or(0.0),
            change: s.changes.get(case).copied(),
            refined: s.refined.get(case).copied().flatten(),
            error: s.error,
        })
        .collect();
    Convergence {
        steps,
        case,
        converged,
        rising,
        left,
        stopped,
        problem: model.problem,
        thermal: model.thermal,
        solution,
    }
}

/// Whether the values rose in each of the last two refinements by more than
/// the tolerance without the change halving.
fn rising(values: &[f64], tolerance: f64) -> bool {
    let [.., a, b, c] = values else {
        return false;
    };
    let share = |from: f64, to: f64| (to - from) / to.abs().max(f64::MIN_POSITIVE);
    let (first, second) = (share(*a, *b), share(*b, *c));
    first > 0.0 && second > tolerance && second > 0.5 * first
}

/// How much more the last value would change on meshes refined on by the
/// same factor, against it (Richardson's extrapolation, as Roache's grid
/// convergence index uses it): each change is `q` times the one before, so
/// `q + q² + … = q / (1 − q)` of the last one is left. None when the
/// changes turn round or do not shrink.
fn left(values: &[f64]) -> Option<f64> {
    let [.., a, b, c] = values else {
        return None;
    };
    let (first, second) = (b - a, c - b);
    let q = second / first;
    (q > 0.0 && q < 0.95 && *c != 0.0).then(|| second.abs() * q / (1.0 - q) / c.abs())
}

/// The element sizes `sizes` (one per element of `problem`'s mesh) as
/// points with sizes, for a mesher's local size field: each element's
/// centroid with its size.
pub fn size_points(problem: &StaticProblem, sizes: &[f64]) -> Vec<(Vec3, f64)> {
    problem
        .mesh
        .elements
        .iter()
        .zip(sizes)
        .map(|(tet, size)| {
            let mut centre = [0.0; 3];
            for k in 0..4 {
                centre = v3::add(centre, problem.mesh.nodes[tet.nodes[k]]);
            }
            (v3::scale(centre, 0.25), *size)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The peak beside a hole, 3 times the pull (Kirsch), approached with
    /// the square of the element size by sizes times 0.7: what is left
    /// after any three solves is the distance from 3.
    #[test]
    fn what_is_left_is_the_distance_from_the_limit() {
        let values: Vec<f64> = (0..5).map(|k| 3.0 - 0.4 * 0.49f64.powi(k)).collect();
        for n in 3..=5 {
            let left = left(&values[..n]).expect("three values");
            let last = values[n - 1];
            assert!((left - (3.0 - last) / last).abs() < 1e-12, "{left}");
        }
        assert_eq!(left(&values[..2]), None);
        assert_eq!(left(&[1.0, 1.2, 1.1]), None);
        assert_eq!(left(&[1.0, 1.1, 1.3]), None);
    }

    /// The stress at a right-angled inner corner goes as h^(0.5445 − 1)
    /// (Williams): 17.6 % more a solve with sizes times 0.7, and never less.
    #[test]
    fn the_peak_of_a_sharp_corner_keeps_rising() {
        let corner: Vec<f64> = (0..6)
            .map(|k| 0.7f64.powf(-0.4555 * f64::from(k)))
            .collect();
        assert!((corner[1] - 1.176).abs() < 1e-3, "{corner:?}");
        assert!((3..=6).all(|n| rising(&corner[..n], 0.02)));
        assert!(!rising(&corner[..2], 0.02));
        // A hole's peak does not.
        let hole: Vec<f64> = (0..6).map(|k| 3.0 - 0.4 * 0.49f64.powi(k)).collect();
        assert!((3..=6).all(|n| !rising(&hole[..n], 0.02)));
    }
}
