// SPDX-License-Identifier: MIT
//! The target Lightest of a topology study and of an infill optimisation
//! (mitcad#6645): the least material that carries the loads with a wanted
//! safety factor and, when given, within a wanted displacement. What the two
//! share in a study: the setting's name, its defaults and its checks
//! ([`wanted`]), and what the checked body of a shape says ([`found_of`],
//! [`buckling_of`]). The search itself is [`mitcad_fea::topology::lightest`].

use serde::{Deserialize, Serialize};

use mitcad_fea::topology::lightest::{Buckling, DEFAULT_FACTOR, Found, Wanted};
use mitcad_fea::topology::{Role, VoxelGrid, VoxelModel};
use mitcad_fea::{BucklingSettings, Control, FeaError, SolverSettings, StaticResult};
use mitcad_vec3 as v3;

use super::topology::Checked;
use super::{Entities, SimulationStudy};

/// A target by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetName {
    /// The least material that holds the wanted safety factor.
    Lightest,
}

/// What a study with the target Lightest wants: its safety factor, 2 when
/// none is given, and its largest displacement (mm).
pub fn wanted(safety_factor: Option<f64>, max_displacement: Option<f64>) -> Wanted {
    Wanted {
        safety_factor: safety_factor.unwrap_or(DEFAULT_FACTOR),
        max_displacement,
    }
}

/// Why the two limits cannot be kept for the study `name`; `lightest` is
/// whether its target is.
pub fn check_limits(
    name: &str,
    lightest: bool,
    safety_factor: Option<f64>,
    max_displacement: Option<f64>,
) -> Result<(), String> {
    let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
    if !positive(safety_factor) {
        return Err(format!("{name}: the safety factor must be positive"));
    }
    if !positive(max_displacement) {
        return Err(format!("{name}: the largest displacement must be positive"));
    }
    if !lightest && max_displacement.is_some() {
        return Err(format!(
            "{name}: a largest displacement belongs to the target Lightest"
        ));
    }
    Ok(())
}

/// What keeps a study with the target Lightest from being checked as a body:
/// supports and loads on edges and vertices, which a shape does not keep.
pub fn problems(study: &SimulationStudy) -> Vec<String> {
    let on_points = |at: &Entities| !at.edges.is_empty() || !at.vertices.is_empty();
    let text = |what: &str, name: &str| {
        format!(
            "{what} {name}: the target Lightest checks the shape as a body, which is held and loaded on faces: choose faces instead of edges and vertices"
        )
    };
    study
        .supports
        .iter()
        .filter(|s| on_points(&s.at))
        .map(|s| text("support", &s.name))
        .chain(
            study
                .loads
                .iter()
                .filter(|l| on_points(&l.at))
                .map(|l| text("load", &l.name)),
        )
        .collect()
}

/// What the analysis of a shape's body found: its volume `volume` (mm³), its
/// lowest safety factor outside the kept regions of the design (the voxels
/// of [`Role::Solid`] and one beside them, as far as they stiffen the
/// material round them), the lowest inside, and the largest displacement of
/// the loaded faces. With it the lowest factor of each node of its mesh.
pub fn found_of(checked: &Checked, model: &VoxelModel, volume: f64) -> (Found, Vec<f64>) {
    let mesh = &checked.problem.mesh;
    let grid = &model.plan.grid;
    let near_kept = beside_kept(grid, &model.roles);
    let strength = model.yield_strength.unwrap_or(0.0);
    let mut factors = vec![f64::INFINITY; mesh.nodes.len()];
    for case in &checked.solution.cases {
        for (stress, lowest) in case.nodal_stress(mesh).iter().zip(&mut factors) {
            let von_mises = stress.von_mises();
            if von_mises > 0.0 {
                *lowest = lowest.min(strength / von_mises);
            }
        }
    }
    let (mut outside, mut inside) = (f64::INFINITY, f64::INFINITY);
    for (factor, point) in factors.iter().zip(&mesh.nodes) {
        if near_kept[grid.cell_index(grid.cell_of(*point))] {
            inside = inside.min(*factor);
        } else {
            outside = outside.min(*factor);
        }
    }
    let found = Found {
        amount: volume,
        // A design of kept regions only is judged by them.
        factor: if outside.is_finite() { outside } else { inside },
        layer_factor: None,
        kept_factor: (outside.is_finite() && inside.is_finite()).then_some(inside),
        displacement: checked.displacement,
    };
    (found, factors)
}

/// The node of a body that is the weakest, for a log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weakest {
    pub place: v3::Vec3,
    /// The share of the nodes that have at least four fifths of its stress: few of
    /// them, and one place decides; many, and the whole body is as weak.
    pub share: f64,
    /// How far it lies from the nearest node of the surface, mm: 0 on it.
    pub deep: f64,
    /// The least and the largest von Mises stress its elements have there, MPa, whose
    /// mean the node's is: far apart, and the mesh is at fault and not the shape.
    pub stresses: [f64; 2],
}

/// Where a checked body is the weakest outside the kept regions, by the lowest
/// safety factors of its nodes ([`found_of`]).
pub fn weakest_of(checked: &Checked, model: &VoxelModel, factors: &[f64]) -> Option<Weakest> {
    let grid = &model.plan.grid;
    let near_kept = beside_kept(grid, &model.roles);
    let mesh = &checked.problem.mesh;
    let judged: Vec<(usize, f64)> = factors
        .iter()
        .copied()
        .enumerate()
        .filter(|(node, _)| !near_kept[grid.cell_index(grid.cell_of(mesh.nodes[*node]))])
        .collect();
    let (weakest, lowest) = judged
        .iter()
        .copied()
        .filter(|(_, factor)| factor.is_finite())
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let as_weak = judged.iter().filter(|(_, f)| 0.8 * f <= lowest).count();
    let place = mesh.nodes[weakest];
    let deep = mesh
        .faces
        .iter()
        .flat_map(|face| mesh.face_nodes(face))
        .map(|node| v3::distance(place, mesh.nodes[node]))
        .fold(f64::INFINITY, f64::min);
    let (mut low, mut high) = (f64::INFINITY, 0.0f64);
    for case in &checked.solution.cases {
        for (element, stresses) in mesh.elements.iter().zip(&case.stress) {
            for (node, stress) in element.nodes.iter().zip(stresses) {
                if *node == weakest {
                    low = low.min(stress.von_mises());
                    high = high.max(stress.von_mises());
                }
            }
        }
    }
    Some(Weakest {
        place,
        share: as_weak as f64 / judged.len() as f64,
        deep,
        stresses: [low, high],
    })
}

/// Each voxel that is kept or touches a kept one.
fn beside_kept(grid: &VoxelGrid, roles: &[Role]) -> Vec<bool> {
    let mut out = vec![false; roles.len()];
    for (cell, _) in roles
        .iter()
        .enumerate()
        .filter(|(_, role)| **role == Role::Solid)
    {
        let ijk = grid.cell_coords(cell);
        let low = ijk.map(|c| c.saturating_sub(1));
        let high: [usize; 3] = std::array::from_fn(|d| (ijk[d] + 1).min(grid.cells[d] - 1));
        for k in low[2]..=high[2] {
            for j in low[1]..=high[1] {
                for i in low[0]..=high[0] {
                    out[grid.cell_index([i, j, k])] = true;
                }
            }
        }
    }
    out
}

/// The lowest buckling multiplier of every load case of a checked body, on
/// its mesh: how many times the loads its thinnest members take before they
/// give way sideways, and where the lowest mode moves the most.
pub fn buckling_of(checked: &Checked, solver: &SolverSettings, control: &Control) -> Vec<Buckling> {
    let mut stopped = false;
    checked
        .solution
        .cases
        .iter()
        .enumerate()
        .map(|(load_case, result)| {
            let mut out = Buckling {
                load_case: result.load_case.clone(),
                multiplier: None,
                place: None,
                why: None,
            };
            if stopped {
                out.why = Some(NOT_WORKED_OUT.to_owned());
                return out;
            }
            // Of modes in tension only the lowest pressed one is looked for
            // on its own, so one is enough.
            let settings = BucklingSettings {
                modes: 1,
                load_case,
            };
            match mitcad_fea::solve_buckling(&checked.problem, &settings, solver, control) {
                Ok(found) => {
                    // The loads' own direction; a negative one is of the
                    // loads turned round.
                    let lowest = found
                        .summary
                        .modes
                        .iter()
                        .zip(&found.shapes.cases)
                        .filter(|(mode, _)| mode.eigenvalue > 0.0)
                        .min_by(|a, b| a.0.eigenvalue.total_cmp(&b.0.eigenvalue));
                    if let Some((mode, shape)) = lowest {
                        out.multiplier = Some(mode.eigenvalue);
                        out.place = Some(checked.problem.mesh.nodes[farthest(shape)]);
                    }
                }
                Err(FeaError::Cancelled) => {
                    stopped = true;
                    out.why = Some(NOT_WORKED_OUT.to_owned());
                }
                Err(e) => out.why = Some(e.to_string()),
            }
            out
        })
        .collect()
}

const NOT_WORKED_OUT: &str = "stopped before it was worked out";

/// The node a mode moves the most.
fn farthest(shape: &StaticResult) -> usize {
    shape.max_displacement().0
}

/// Per load case the movement of the node that moves the farthest of those it
/// loads.
pub fn loaded_displacements(
    forces: &[Vec<v3::Vec3>],
    cases: &[Vec<(usize, f64)>],
    results: &[StaticResult],
) -> Vec<v3::Vec3> {
    let of_case = |(loads, result): (&Vec<(usize, f64)>, &StaticResult)| {
        let loaded = |node: usize| {
            loads
                .iter()
                .any(|&(load, factor)| factor != 0.0 && forces[load][node] != [0.0; 3])
        };
        result
            .displacement
            .iter()
            .enumerate()
            .filter(|(node, _)| loaded(*node))
            .map(|(_, moved)| *moved)
            .max_by(|a, b| v3::norm(*a).total_cmp(&v3::norm(*b)))
            .unwrap_or([0.0; 3])
    };
    cases.iter().zip(results).map(of_case).collect()
}

/// The largest of the load cases' movements, mm.
pub fn largest(moved: &[v3::Vec3]) -> f64 {
    moved
        .iter()
        .map(|moved| v3::norm(*moved))
        .fold(0.0, f64::max)
}
