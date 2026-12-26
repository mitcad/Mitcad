// SPDX-License-Identifier: MIT
//! Mesh convergence in a study's solve (mitcad#1335 section 7.5,
//! mitcad#3330): a static study whose convergence option is on is solved,
//! its bodies meshed again finer (everywhere, or where the
//! Zienkiewicz–Zhu estimate finds the error large) and solved again, until
//! the watched result of every load case changes less than the study's
//! tolerance between two solves or the number of solves runs out
//! (`mitcad_fea::convergence`). A thermal stress study's temperatures are
//! solved again on each mesh (mitcad#sim-mend-mesh).
//! The results are the last solve's; the history (each solve's mesh, the
//! watched value, its change and the estimated error) is kept with the
//! mesh's information, which the study's results query returns.
//!
//! Meshing again:
//! - **everywhere:** the body's sizes times the refinement factor (0.7) for
//!   each refinement: the largest and smallest element, the local sizes,
//!   the arc an element spans on a curved face, the elements along the
//!   body's short edges and in thin tubes and the growth between them
//!   (`MeshSizes::finer`);
//! - **where the error is large:** the sizes of the last mesh kept, and for
//!   every element whose size the estimate asks to shrink, a box around it
//!   with the new size, the elements gathered into boxes a few elements
//!   across (each box the smallest size of its elements).

use std::collections::BTreeMap;

use mitcad_fea::convergence::{
    Convergence, ConvergenceSettings, Model, Refine, Refinement, Watched, converge_model,
};
use mitcad_fea::estimate::element_sizes;
use mitcad_fea::store::StoredResults;
use mitcad_fea::{Control, FeaError, Material, StaticProblem, ThermalSolution};
use mitcad_tetmesh::{LocalRegion, LocalSize as TetLocalSize, MeshError, MeshInfo};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::mesher::{AnalysisBody, mesh_analysis_body};
use super::meshing::Meshing;
use super::problem::{
    BodyInput, SizedBy, build_problem, join_bodies, solve_error, solver_settings, static_problem,
};
use super::thermal::{ThermalInputs, coarse_for_heat, thermal_strain, with_coarse_for_heat};
use super::{SimulationStudy, StudyKind, mesh_info_json};

/// The most solves a study's convergence may run.
pub const MAX_SOLVES: usize = 10;
/// Each size's factor per refinement everywhere.
pub const GLOBAL_FACTOR: f64 = 0.7;

fn default_tolerance() -> f64 {
    0.02
}

fn default_solves() -> usize {
    5
}

/// Where the mesh is refined between solves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConvergenceRefinement {
    /// Every element smaller by the same factor.
    #[default]
    Global,
    /// The elements where the estimated error is large.
    Local,
}

/// The result whose change decides convergence, in every load case.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConvergenceWatch {
    /// The largest von Mises stress.
    #[default]
    MaxVonMises,
    /// The largest displacement.
    MaxDisplacement,
    /// The von Mises stress at the probe point.
    Probe,
}

/// A static or thermal stress study's mesh convergence (mitcad#1335
/// section 7.5; thermal stress: mitcad#sim-mend-mesh).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StudyConvergence {
    #[serde(default)]
    pub refinement: ConvergenceRefinement,
    #[serde(default)]
    pub watch: ConvergenceWatch,
    /// The point a probe watches (mm); with `watch` `probe` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe: Option<[f64; 3]>,
    /// The watched value has settled when it changes less than this share
    /// between two solves (0.02: 2 %).
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// The most solves, the first one included.
    #[serde(default = "default_solves")]
    pub max_solves: usize,
}

impl Default for StudyConvergence {
    fn default() -> Self {
        Self {
            refinement: ConvergenceRefinement::Global,
            watch: ConvergenceWatch::MaxVonMises,
            probe: None,
            tolerance: default_tolerance(),
            max_solves: default_solves(),
        }
    }
}

impl StudyConvergence {
    /// Why the study's convergence cannot be kept, if it cannot.
    pub fn check(&self, kind: StudyKind) -> Result<(), String> {
        if !matches!(kind, StudyKind::Static | StudyKind::ThermalStress) {
            return Err("mesh convergence is for static and thermal stress studies".to_owned());
        }
        if !(self.tolerance.is_finite() && self.tolerance > 0.0 && self.tolerance < 1.0) {
            return Err("the convergence tolerance must be between 0 and 100 %".to_owned());
        }
        if !(2..=MAX_SOLVES).contains(&self.max_solves) {
            return Err(format!(
                "mesh convergence needs from 2 to {MAX_SOLVES} solves"
            ));
        }
        match (self.watch, self.probe) {
            (ConvergenceWatch::Probe, None) => {
                Err("the convergence probe needs a point".to_owned())
            }
            (ConvergenceWatch::Probe, Some(point)) if !point.iter().all(|v| v.is_finite()) => {
                Err("the convergence probe's point is not finite".to_owned())
            }
            (ConvergenceWatch::MaxVonMises | ConvergenceWatch::MaxDisplacement, Some(_)) => {
                Err("a convergence probe point is for a watched probe only".to_owned())
            }
            _ => Ok(()),
        }
    }

    /// The solver's settings of the convergence.
    pub fn settings(&self) -> ConvergenceSettings {
        ConvergenceSettings {
            refinement: match self.refinement {
                ConvergenceRefinement::Global => Refinement::Global,
                ConvergenceRefinement::Local => Refinement::Local,
            },
            watched: match (self.watch, self.probe) {
                (ConvergenceWatch::MaxDisplacement, _) => Watched::MaxDisplacement,
                (ConvergenceWatch::Probe, Some(point)) => Watched::Probe(point),
                _ => Watched::MaxVonMises,
            },
            tolerance: self.tolerance,
            max_solves: self.max_solves,
            global_factor: GLOBAL_FACTOR,
        }
    }
}

/// A body of a converging solve: what it is meshed again from.
pub struct ConvergingBody {
    pub name: String,
    pub material: Material,
    pub body: AnalysisBody,
}

/// The history as the results keep it (in the mesh's information, as
/// `convergence`): `load_case` the one it is of, when the study has
/// several.
pub fn history_json(convergence: &StudyConvergence, found: &Convergence) -> serde_json::Value {
    let cases = &found.solution.cases;
    let load_case = cases
        .get(found.case)
        .filter(|_| cases.len() > 1)
        .map(|case| case.load_case.as_str());
    let steps: Vec<serde_json::Value> = found
        .steps
        .iter()
        .map(|step| {
            serde_json::json!({
                "nodes": step.nodes,
                "elements": step.elements,
                "dofs": step.dofs,
                "value": step.value,
                "change": step.change,
                "refined": step.refined,
                "error": step.error,
            })
        })
        .collect();
    serde_json::json!({
        "refinement": convergence.refinement,
        "watch": convergence.watch,
        "probe": convergence.probe,
        "tolerance": convergence.tolerance,
        "load_case": load_case,
        "converged": found.converged,
        "rising": found.rising,
        "left": found.left,
        "stopped": found.stopped.as_ref().map(ToString::to_string),
        "steps": steps,
    })
}

/// Boxes around the elements of `body` (in the joined mesh) whose size the
/// estimate asks to shrink, with their new sizes: the elements gathered by
/// a grid of cells two of their mean size across.
fn refinement_boxes(problem: &StaticProblem, sizes: &[f64], body: usize) -> Vec<TetLocalSize> {
    let mesh = &problem.mesh;
    let current = element_sizes(mesh);
    let mut chosen: Vec<(Vec3, f64, f64)> = Vec::new();
    for (index, tet) in mesh.elements.iter().enumerate() {
        if tet.body != body {
            continue;
        }
        let (Some(&now), Some(&wanted)) = (current.get(index), sizes.get(index)) else {
            continue;
        };
        if !(wanted > 0.0 && wanted < 0.95 * now) {
            continue;
        }
        let mut centre = [0.0; 3];
        for k in 0..4 {
            centre = v3::add(centre, mesh.nodes[tet.nodes[k]]);
        }
        chosen.push((v3::scale(centre, 0.25), now, wanted));
    }
    if chosen.is_empty() {
        return Vec::new();
    }
    let cell = 2.0 * chosen.iter().map(|c| c.1).sum::<f64>() / chosen.len() as f64;
    let mut cells: BTreeMap<[i64; 3], (Vec3, Vec3, f64)> = BTreeMap::new();
    for (centre, now, wanted) in chosen {
        let key = centre.map(|x| (x / cell).floor() as i64);
        let reach = 0.5 * now;
        let low = centre.map(|x| x - reach);
        let high = centre.map(|x| x + reach);
        let entry = cells.entry(key).or_insert((low, high, wanted));
        for k in 0..3 {
            entry.0[k] = entry.0[k].min(low[k]);
            entry.1[k] = entry.1[k].max(high[k]);
        }
        entry.2 = entry.2.min(wanted);
    }
    cells
        .into_values()
        .map(|(low, high, size)| TetLocalSize {
            region: LocalRegion::Box { low, high },
            size,
        })
        .collect()
}

fn mesh_error(name: &str, e: MeshError) -> FeaError {
    match e {
        MeshError::Cancelled => FeaError::Cancelled,
        other => FeaError::Setup(format!("body {name} cannot be meshed again: {other}")),
    }
}

/// What was made for a solve besides its problem: the meshes' checks and a
/// thermal stress study's heat conduction.
struct Made {
    infos: Vec<(String, MeshInfo)>,
    heat: Option<ThermalSolution>,
}

/// The problem of the study on its bodies' meshes, a thermal stress
/// study's with its temperatures solved on them.
fn problem_on(
    study: &SimulationStudy,
    thermal: Option<&ThermalInputs>,
    bodies: Vec<BodyInput>,
    control: &Control,
) -> Result<(Model, Option<ThermalSolution>), String> {
    let Some(inputs) = thermal else {
        let model = Model {
            problem: build_problem(study, bodies)?,
            thermal: None,
        };
        return Ok((model, None));
    };
    let joined = join_bodies(bodies)?;
    let (strain, heat) = thermal_strain(study, &joined, inputs, &solver_settings(study), control)?;
    let model = Model {
        problem: static_problem(study, joined)?,
        thermal: Some(strain),
    };
    Ok((model, heat))
}

/// Solves a static or thermal stress study with mesh convergence: `first`
/// the bodies as first meshed (with their checks `first_infos`), `bodies`
/// what each is meshed again from (in the same order), `thermal` a thermal
/// stress study's inputs. The results are the last solve's, the history in
/// their mesh's information.
#[allow(clippy::too_many_arguments)]
pub fn solve_converging(
    study: &SimulationStudy,
    convergence: &StudyConvergence,
    key: String,
    first: Vec<BodyInput>,
    first_infos: Vec<(String, MeshInfo)>,
    mut bodies: Vec<ConvergingBody>,
    thermal: Option<&ThermalInputs>,
    control: &Control,
    meshing: &Meshing,
) -> Result<StoredResults, String> {
    let names: Vec<String> = first.iter().map(|body| body.name.clone()).collect();
    let (model, heat) = problem_on(study, thermal, first, control)?;
    let solver = solver_settings(study);
    let settings = convergence.settings();
    // By solve: the results are the last mesh's that was solved, which is
    // not the last one made when that did not fit in the memory.
    let mut made = vec![Made {
        infos: first_infos,
        heat,
    }];
    let mut remesh = |refine: Refine<'_>| -> Result<Model, FeaError> {
        control.check()?;
        let count = bodies.len();
        let mut inputs = Vec::with_capacity(count);
        let mut infos = Vec::with_capacity(count);
        meshing.begin(count);
        for (index, converging) in bodies.iter_mut().enumerate() {
            match settings.refinement {
                Refinement::Global => {
                    let diagonal = converging.body.surface.triangulation.diagonal();
                    converging.body.sizes = converging.body.sizes.finer(GLOBAL_FACTOR, diagonal);
                }
                Refinement::Local => {
                    let boxes = refinement_boxes(refine.problem, &refine.sizes, index);
                    converging.body.sizes.local.extend(boxes);
                }
            }
            control.report(mitcad_fea::Stage::Mesh, index as f64 / count as f64);
            let start = std::time::Instant::now();
            let body = meshing.start(index, &converging.name);
            let meshed = mesh_analysis_body(&converging.body, &body);
            meshing.finish(index);
            let (mesh, mut info) = meshed.map_err(|e| mesh_error(&converging.name, e))?;
            // Its meshing time (mitcad#5178).
            info.seconds = start.elapsed().as_secs_f64();
            infos.push((converging.name.clone(), info));
            inputs.push(BodyInput {
                name: converging.name.clone(),
                material: converging.material.clone(),
                mesh,
            });
        }
        control.report(mitcad_fea::Stage::Mesh, 1.0);
        let (model, heat) = problem_on(study, thermal, inputs, control).map_err(|e| {
            // A cancel says so and gives no results.
            if control.check().is_err() {
                FeaError::Cancelled
            } else {
                FeaError::Setup(e)
            }
        })?;
        made.push(Made { infos, heat });
        Ok(model)
    };
    let found = converge_model(model, &mut remesh, &solver, &settings, control)
        .map_err(|e| solve_error(e, SizedBy::Elements))?;
    made.truncate(found.steps.len());
    let Made { infos, heat } = made.pop().unwrap_or(Made {
        infos: Vec::new(),
        heat: None,
    });
    let mut info = if infos.is_empty() {
        serde_json::json!({})
    } else {
        mesh_info_json(&infos)
    };
    info["convergence"] = history_json(convergence, &found);
    let coarse = found.thermal.as_ref().and_then(|strain| {
        // A study with bolts is not refined (`SimulationStudy::check`).
        let mesh = &found.problem.mesh;
        coarse_for_heat(&found.problem, strain, mesh, &found.solution, false)
    });
    Ok(StoredResults {
        key,
        mesh: found.problem.mesh,
        bodies: names,
        mesh_info: with_coarse_for_heat(info.to_string(), coarse),
        solution: found.solution,
        eigen: None,
        thermal: heat,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    })
}
