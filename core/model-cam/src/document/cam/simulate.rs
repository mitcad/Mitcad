// SPDX-License-Identifier: MIT
//! The `cam_simulate` query (mitcad#1013, phase 3; docs/cam.md "Stock
//! simulation"): a setup's program, computed now, cut out of its stock on
//! a height map (`mitcad_cam::stock`) in work coordinates.
//!
//! - **The stock** is the setup's: its box, its round bar, or the stock body's mesh seen
//!   from above (its highest surface over each node, on its lowest point).
//! - **The grid** spans the stock's box, an eighth of the smallest tool's
//!   diameter apart (or the `resolution` asked), coarser until it has at
//!   most `max_nodes` nodes.
//! - **Heights** go out as runs to the micrometre (`HeightMap::runs`):
//!   pairs of a height (µm) and a count of nodes, row by row from the
//!   grid's origin; a snapshot (`frames`) as its changes from the one
//!   before, a pair `0, -n` for `n` nodes unchanged.
//! - **The material left** is measured against the setup's bodies (each
//!   meshed and seen from above on the same grid): over them (the
//!   thickness left, its mean, the thickest places, the gouges) and beside
//!   them.
//! - **The pieces cut free** with nothing holding them after the last move
//!   (`loose_pieces`, mitcad#7308): a warning, nothing is refused for them.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::{SetupFrame, turning};
use crate::cam::Stock;
use crate::cam::engine::TriMesh;
use crate::cam::engine::machine::Bounds;
use crate::cam::engine::pattern::CopyPlace;
use crate::cam::engine::stock::{
    self as sim, Grid, HeightMap, MAX_NODES, Place, RapidCut, Remaining, finest_step,
    loose::{CutAway, LoosePiece, MIN_LOOSE_AREA, loose_pieces},
};
use crate::cam::simulate::{
    MAX_FRAMES, REMAINING_TOLERANCE, SimulateOptions, SimulatePlace, SimulateResult,
};
use crate::cam::{CamSetup, SetupRef};
use crate::exchange::{MeshTolerance, TriangleMesh};
use crate::ids::BodyUid;
use crate::kernel::{Kernel, KernelError};
use crate::transform::Transform;

/// The most nodes of the grid the run-alone check (LK0) cuts on: coarse
/// enough to cost little on every Generate and Simulate, fine enough for a
/// rapid into the stock (deeper than the tolerance at any node).
pub(super) const ALONE_NODES: usize = 250_000;

/// How closely a body is meshed for a grid: a quarter of its step, from
/// a micrometre to 0.05 mm.
pub(super) fn mesh_deviation(grid: &Grid) -> f64 {
    (grid.step[0].min(grid.step[1]) / 4.0).clamp(0.001, 0.05)
}

/// A piece cut free as an answer has it, without its operation.
pub(super) fn loose_piece_json(piece: &LoosePiece) -> Value {
    json!({
        "message": piece.message,
        "size": piece.size,
        "at": piece.at,
        "area": piece.area,
    })
}

/// How closely the part is meshed for a grid that a cut is held against:
/// no coarser than the toolpaths' own meshes, or a tool that follows the
/// part exactly is said to cut into it.
pub(super) fn part_deviation(grid: &Grid) -> f64 {
    mesh_deviation(grid).min(super::CAM_SURFACE_DEVIATION)
}

/// Commands and queries of this file, on a document.
pub trait CamSimulateCommands<K: Kernel> {
    /// The `cam_simulate` query (the module's documentation): `{setup,
    /// work, grid, until, rapid_cuts, loose_pieces, removed, lowest}` (with
    /// `rapid_cuts_alone` for `alone`, LK0) with `initial`,
    /// `heights`, `frames` and `part` (runs) for `result: heights`, and
    /// `remaining` when the setup has bodies. Refused while an operation
    /// fails.
    fn cam_simulate_json(
        &self,
        setup: &SetupRef,
        options: &SimulateOptions,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamSimulateCommands<K> for Document<K> {
    fn cam_simulate_json(
        &self,
        setup: &SetupRef,
        options: &SimulateOptions,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        // A lathe setup's stock is its turned section (mitcad#1869).
        if self.cam_on_lathe(&self.state().cam.setups[index]) {
            return self.turning_simulate_json(index, options.resolution, options.tolerance);
        }
        let setup = &self.state().cam.setups[index];
        let run = self.compute_cam_setup(index, None)?;
        let (program, places) = self.cam_program_placed(setup, &run).map_err(invalid)?;
        let sf = run.frame.as_ref().map_err(|e| invalid(e.clone()))?;
        let place = |p: &SimulatePlace| -> Result<Place, ModelError> {
            let operation = places
                .iter()
                .position(|q| q.id == p.operation && (p.copy.is_none() || q.copy == p.copy))
                .ok_or_else(|| {
                    invalid(if p.copy.is_some() {
                        "That copy of the operation is not in the setup's program: its pattern skips it or is suppressed."
                    } else {
                        "That operation is not in the setup's program: it is suppressed or in another setup."
                    })
                })?;
            let moves = program.operations[operation].toolpath.moves.len();
            Ok(Place {
                operation,
                move_index: p.move_index.min(moves.saturating_sub(1)),
            })
        };
        // A pattern's copy says which (PT1); without patterns as before.
        let copy_of = |index: usize, mut value: Value| {
            if let Some(copy) = places[index].copy {
                value["copy"] = json!(copy);
            }
            value
        };
        let until = options.until.as_ref().map(place).transpose()?;
        if options.frames.len() > MAX_FRAMES {
            return Err(invalid(format!(
                "Ask for at most {MAX_FRAMES} snapshots of the stock."
            )));
        }
        let mut frames: Vec<Place> = options.frames.iter().map(place).collect::<Result<_, _>>()?;
        frames.sort();
        frames.dedup();
        let finest = options
            .resolution
            .filter(|r| r.is_finite() && *r > 0.0)
            .unwrap_or_else(|| finest_step(&program));
        let max_nodes = options.max_nodes.unwrap_or(MAX_NODES).max(4);

        // The stock before the cut.
        let initial = self
            .cam_stock_map_placed(setup, sf, finest, max_nodes)
            .map_err(invalid)?;
        let grid = initial.grid;

        // The bodies machined, seen from above on the same grid.
        let bodies = self.cam_setup_bodies(setup).map_err(invalid)?;
        let part = if bodies.is_empty() {
            None
        } else {
            let mesh = self
                .cam_part_mesh(&bodies, sf, part_deviation(&grid))
                .map_err(invalid)?;
            // The part at every copy of the stock (PT1).
            let places = self.cam_stock_places(setup, sf).map_err(invalid)?;
            Some(HeightMap::top_of_mesh(
                grid,
                initial.bottom,
                &super::patterns::placed_mesh(&mesh, &places),
            ))
        };

        // The cut, with its snapshots.
        let heights = options.result == SimulateResult::Heights;
        let mut last = initial.clone();
        let mut snapshots: Vec<Value> = Vec::new();
        let mut next = 0usize;
        // What each operation cut away: which one frees a piece.
        let mut cut_away = CutAway::new(&initial);
        let simulated = sim::simulate(&program, initial.clone(), until, |at, map| {
            if at.move_index + 1 == program.operations[at.operation].toolpath.moves.len() {
                cut_away.after(at.operation, map);
            }
            while heights && next < frames.len() && frames[next] <= at {
                let f = frames[next];
                snapshots.push(copy_of(
                    f.operation,
                    json!({
                        "operation": places[f.operation].id,
                        "move": f.move_index,
                        "runs": map.runs_since(&last),
                    }),
                ));
                last.z.copy_from_slice(&map.z);
                next += 1;
            }
        });
        let place_json = |p: Place| {
            copy_of(
                p.operation,
                json!({"operation": places[p.operation].id, "move": p.move_index}),
            )
        };
        let rapid_cuts: Vec<Value> = simulated
            .rapid_cuts
            .iter()
            .map(|c| {
                copy_of(
                    c.operation,
                    json!({
                        "message": c.message,
                        "operation": places[c.operation].id,
                        "move": c.move_index,
                        "leg": c.leg,
                        "depth": c.depth,
                        "at": c.at,
                    }),
                )
            })
            .collect();
        let mut loose = loose_pieces(&initial, &simulated.stock, MIN_LOOSE_AREA);
        if let Some(last) = simulated.last {
            // Stopped within an operation (`until`): that one as far as it cut.
            cut_away.after(last.operation, &simulated.stock);
        }
        cut_away.name(&initial, &program, &mut loose);
        let loose: Vec<Value> = loose
            .iter()
            .map(|piece| {
                let mut value = loose_piece_json(piece);
                let Some(operation) = piece.operation else {
                    return value;
                };
                value["operation"] = json!(places[operation].id);
                copy_of(operation, value)
            })
            .collect();
        let mut out = json!({
            "setup": setup.id,
            "work": Self::cam_frame_json(&run.frame),
            "grid": {
                "origin": grid.origin,
                "step": grid.step,
                "nx": grid.nx,
                "ny": grid.ny,
                "bottom": initial.bottom,
                "top": initial.top(),
            },
            "until": simulated.last.map(place_json),
            "rapid_cuts": rapid_cuts,
            "loose_pieces": loose,
            "removed": simulated.removed,
            "lowest": simulated.stock.lowest(),
        });
        if options.alone {
            out["rapid_cuts_alone"] = sim::rapid_cuts_alone(&program, &initial)
                .iter()
                .map(|c| {
                    copy_of(
                        c.operation,
                        json!({
                            "message": c.message,
                            "operation": places[c.operation].id,
                            "move": c.move_index,
                            "leg": c.leg,
                            "depth": c.depth,
                            "at": c.at,
                        }),
                    )
                })
                .collect::<Vec<Value>>()
                .into();
        }
        if heights {
            out["initial"] = json!(initial.runs());
            out["heights"] = json!(simulated.stock.runs());
            out["frames"] = json!(snapshots);
        }
        if let Some(part) = &part {
            if heights {
                out["part"] = json!(part.runs());
            }
            let tolerance = options
                .tolerance
                .filter(|t| t.is_finite() && *t >= 0.0)
                .unwrap_or(REMAINING_TOLERANCE);
            let spacing = program
                .operations
                .iter()
                .map(|op| op.tool.diameter)
                .fold(f64::INFINITY, f64::min);
            let spacing = if spacing.is_finite() { spacing } else { 1.0 };
            let left = sim::remaining(&simulated.stock, part, tolerance, spacing);
            out["remaining"] = Self::cam_remaining_json(&left, sf);
        }
        Ok(out)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamSimulateOps<K: Kernel> {
    /// The bodies' meshes, placed and in work coordinates, as one mesh.
    fn cam_work_mesh(
        &self,
        bodies: &[(BodyUid, Transform)],
        sf: &SetupFrame,
        deviation: f64,
    ) -> Result<TriMesh, String>;

    /// [`Self::cam_work_mesh`] measured against the bodies' surfaces, for
    /// a mill's simulation: a wall the mesh cut short would show cuts into
    /// the part that are none, and hide those that are.
    fn cam_part_mesh(
        &self,
        bodies: &[(BodyUid, Transform)],
        sf: &SetupFrame,
        deviation: f64,
    ) -> Result<TriMesh, String>;

    fn cam_mesh_with(
        &self,
        bodies: &[(BodyUid, Transform)],
        sf: &SetupFrame,
        deviation: f64,
        read: impl Fn(&K::Shape, &MeshTolerance) -> Result<TriangleMesh, KernelError>,
    ) -> Result<TriMesh, String>;

    /// The rapids that cut the uncut stock when each operation of
    /// `program` runs on its own (LK0, `stock::rapid_cuts_alone`): from
    /// the setup's stock on the tools' grid, with at most [`ALONE_NODES`]
    /// nodes.
    fn cam_rapid_cuts_alone(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        program: &crate::cam::engine::Program,
    ) -> Result<Vec<RapidCut>, String>;

    /// A setup's stock before the cut as a height map: its box, its round bar, or the
    /// stock body's mesh seen from above, on a grid `finest` apart when it
    /// can be with at most `max_nodes` nodes (the simulation's, and a rest
    /// machining's from earlier operations, mitcad#2821).
    fn cam_stock_map(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        finest: f64,
        max_nodes: usize,
    ) -> Result<HeightMap, String>;

    /// The material left as JSON, each place in work coordinates (`at`)
    /// and in the model (`model`).
    fn cam_remaining_json(left: &Remaining, sf: &SetupFrame) -> Value;
}

impl<K: Kernel> CamSimulateOps<K> for Document<K> {
    fn cam_work_mesh(
        &self,
        bodies: &[(BodyUid, Transform)],
        sf: &SetupFrame,
        deviation: f64,
    ) -> Result<TriMesh, String> {
        self.cam_mesh_with(bodies, sf, deviation, |shape, tolerance| {
            self.kernel().triangle_mesh(shape, tolerance)
        })
    }

    fn cam_part_mesh(
        &self,
        bodies: &[(BodyUid, Transform)],
        sf: &SetupFrame,
        deviation: f64,
    ) -> Result<TriMesh, String> {
        self.cam_mesh_with(bodies, sf, deviation, |shape, tolerance| {
            self.kernel().measured_triangle_mesh(shape, tolerance)
        })
    }

    fn cam_mesh_with(
        &self,
        bodies: &[(BodyUid, Transform)],
        sf: &SetupFrame,
        deviation: f64,
        read: impl Fn(&K::Shape, &MeshTolerance) -> Result<TriangleMesh, KernelError>,
    ) -> Result<TriMesh, String> {
        let tolerance = MeshTolerance {
            deviation,
            angle: 15.0_f64.to_radians(),
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut out = TriMesh::default();
        for (body, placement) in bodies {
            let Some(shape) = self.body_shape(*body) else {
                continue;
            };
            let mesh = read(shape, &tolerance).map_err(|_| {
                "A body of the setup cannot be meshed for the simulation.".to_owned()
            })?;
            let base = out.vertices.len() as u32;
            out.vertices.extend(
                mesh.vertices
                    .iter()
                    .map(|p| sf.frame.to_work(placement.apply_point(*p))),
            );
            out.triangles
                .extend(mesh.triangles.iter().map(|t| t.map(|i| i + base)));
        }
        Ok(out)
    }

    fn cam_rapid_cuts_alone(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        program: &crate::cam::engine::Program,
    ) -> Result<Vec<RapidCut>, String> {
        let raw = self.cam_stock_map_placed(setup, sf, finest_step(program), ALONE_NODES)?;
        Ok(sim::rapid_cuts_alone(program, &raw))
    }

    fn cam_stock_map(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        finest: f64,
        max_nodes: usize,
    ) -> Result<HeightMap, String> {
        Ok(match &setup.stock {
            // A nest's sheet is the box of its stock (mitcad#3362).
            _ if sf.nest.is_some() => HeightMap::of_box(
                &Bounds {
                    min: sf.stock_min,
                    max: sf.stock_max,
                },
                finest,
                max_nodes,
            ),
            Stock::AroundBodies { .. } | Stock::Fixed { .. } => HeightMap::of_box(
                &Bounds {
                    min: sf.stock_min,
                    max: sf.stock_max,
                },
                finest,
                max_nodes,
            ),
            Stock::Round { .. } => {
                let grid = Grid::for_stock(
                    [sf.stock_min[0], sf.stock_min[1]],
                    [sf.stock_max[0], sf.stock_max[1]],
                    finest,
                    max_nodes,
                );
                let bar = sf.round_bar().ok_or(turning::ROUND_ON_LATHE)?;
                HeightMap::of_bar(grid, &bar, &[CopyPlace::default()])
            }
            Stock::Body { body, occurrence } => {
                let grid = Grid::for_stock(
                    [sf.stock_min[0], sf.stock_min[1]],
                    [sf.stock_max[0], sf.stock_max[1]],
                    finest,
                    max_nodes,
                );
                let placed = self.cam_body_placed(&crate::cam::CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                let mesh = self.cam_part_mesh(&[placed], sf, mesh_deviation(&grid))?;
                HeightMap::top_of_mesh(grid, sf.stock_min[2], &mesh)
            }
        })
    }

    fn cam_remaining_json(left: &Remaining, sf: &SetupFrame) -> Value {
        let places = |found: &[sim::Thickness]| -> Vec<Value> {
            found
                .iter()
                .map(|t| {
                    json!({
                        "at": t.at,
                        "model": sf.frame.to_model(t.at),
                        "thickness": t.thickness,
                    })
                })
                .collect()
        };
        json!({
            "tolerance": left.tolerance,
            "max": left.max,
            "mean": left.mean,
            "volume": left.volume,
            "area": left.area,
            "thickest": places(&left.thickest),
            "gouge": left.gouge,
            "gouges": places(&left.gouges),
            "beside": left.beside,
            "beside_volume": left.beside_volume,
            "part_nodes": left.part_nodes,
            "beside_nodes": left.beside_nodes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::CAM_SURFACE_DEVIATION;
    use super::*;

    /// However coarse the stock's grid is, a cut is held against a part
    /// meshed no coarser than the toolpaths' own meshes.
    #[test]
    fn the_part_a_cut_is_held_against_is_never_meshed_coarser_than_the_toolpaths() {
        for step in [0.002, 0.01, 0.02, 0.1, 0.25, 1.25, 10.0] {
            let grid = Grid::covering([0.0, 0.0], [100.0, 100.0], step);
            let deviation = part_deviation(&grid);
            assert!(deviation > 0.0 && deviation <= CAM_SURFACE_DEVIATION);
            assert!(deviation <= mesh_deviation(&grid));
        }
    }
}
