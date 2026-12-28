// SPDX-License-Identifier: MIT
//! Topology studies in the document (mitcad#1335 section 13, mitcad#3281;
//! the study's data in `crate::simulation::topology`): the closed surfaces
//! of their obstacles for the solve, the obstacles' versions in the
//! results' key, and Make Body: the optimised shape (the densities'
//! iso-surface, smoothed) added as a mesh body and turned into a solid by
//! Convert Mesh's Faceted solid (mitcad#1082), which hides the mesh body;
//! one undo step. A conversion that fails is refused with its reason, and
//! the design, Undo and Redo are as before the command, also when a cancel
//! made it fail (mitcad#6792).

use mitcad_fea::topology::Surface;

use super::simulation_job_reading::{JobReading, cancelled};
use super::{Document, ModelError, invalid};
use crate::exchange::{BaseInput, ImportBody, MeshTolerance};
use crate::features::mesh_convert::{ConvertMode, MAX_TOLERANCE, MIN_TOLERANCE};
use crate::features::{FeatureDef, MeshConvertDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::simulation::topology::{MAX_SMOOTHING, TopologyInputs, shape_of};
use crate::simulation::{SimulationStudy, StudyKind};
use crate::transform::Transform;

/// What Make Body made.
#[derive(Debug, Clone, PartialEq)]
pub struct TopologyBody {
    /// The base feature holding the mesh body.
    pub mesh_feature: String,
    /// The Convert Mesh feature.
    pub feature: String,
    /// The solid body and its name.
    pub body: BodyUid,
    pub body_name: String,
    /// The shape's triangles and volume.
    pub triangles: usize,
    pub volume: f64,
    /// Pieces of the shape dropped as too small.
    pub dropped: usize,
}

/// A topology study's kept bodies, and what reads its obstacles' surfaces.
type TopologyRead = (Option<TopologyInputs>, Option<JobReading<Vec<Surface>>>);

impl<K: Kernel> Document<K> {
    /// A topology study's kept bodies in their placements, and what reads
    /// its obstacles' closed surfaces in the job (mitcad#6426), each where
    /// its occurrence places it in the design as the study's bodies are
    /// (mitcad#4810); neither for another kind of study. Refused in words
    /// for an obstacle that is gone, cannot be placed or lies where a body
    /// the study analyses lies; one that cannot be triangulated is refused
    /// by the job.
    pub(super) fn topology_inputs(
        &self,
        study: &SimulationStudy,
    ) -> Result<TopologyRead, ModelError> {
        if study.kind != StudyKind::Topology {
            return Ok((None, None));
        }
        self.check_topology_placements(study).map_err(invalid)?;
        let tolerance = MeshTolerance {
            deviation: 0.05,
            angle: 0.3,
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut names = Vec::with_capacity(study.topology.obstacles.len());
        let mut shapes = Vec::with_capacity(study.topology.obstacles.len());
        for obstacle in &study.topology.obstacles {
            let name = self.body_name(obstacle.body);
            let shape = self
                .simulation_body_shape(obstacle)
                .ok_or_else(|| invalid(format!("obstacle {name} is gone")))?
                .map_err(|e| {
                    invalid(format!(
                        "obstacle {name} cannot be placed where its component is: {e}"
                    ))
                })?;
            shapes
                .push(self.copied_for_estimate(&shape).map_err(|e| {
                    invalid(format!("obstacle {name} cannot be triangulated: {e}"))
                })?);
            names.push(name);
        }
        let obstacles = self.job_reading(shapes, move |kernel, shapes, stopped| {
            let mut obstacles: Vec<Surface> = Vec::with_capacity(shapes.len());
            for (name, shape) in names.iter().zip(shapes) {
                if stopped() {
                    return Err(cancelled());
                }
                let mesh = kernel
                    .triangle_mesh(shape, &tolerance)
                    .map_err(|e| format!("obstacle {name} cannot be triangulated: {e}"))?;
                obstacles.push(
                    mesh.triangles
                        .iter()
                        .map(|t| t.map(|v| mesh.vertices[v as usize]))
                        .collect(),
                );
            }
            Ok(obstacles)
        });
        let kept_bodies = study
            .topology
            .kept_indices(study, &|body| self.simulation_body_path(body));
        let inputs = TopologyInputs {
            obstacles: Vec::new(),
            kept_bodies: Some(kept_bodies),
        };
        Ok((Some(inputs), Some(obstacles)))
    }

    /// Why a topology study's kept bodies and obstacles cannot be placed
    /// (mitcad#4810): a kept body in a placement the study does not have
    /// it in, an obstacle in a placement the study analyses, or an
    /// occurrence path that does not place the body's component.
    pub(super) fn check_topology_placements(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        let settings = &study.topology;
        for body in settings.keep_bodies.iter().chain(&settings.obstacles) {
            if body.occurrence.is_empty() {
                continue;
            }
            let placed =
                path_component(&self.state.assembly, ComponentUid::ROOT, &body.occurrence.0)
                    .map_err(|e| format!("{name}: {e}"))?;
            if self.body_component(body.body) != Some(placed) {
                return Err(format!(
                    "{name}: body {} is not in the component that its occurrence places",
                    self.body_name(body.body)
                ));
            }
        }
        for kept in &settings.keep_bodies {
            if !kept.occurrence.is_empty()
                && !study.bodies.iter().any(|b| {
                    b.body == kept.body && self.simulation_body_path(b) == kept.occurrence.0
                })
            {
                return Err(format!(
                    "{name}: kept body {} is not one of the study's bodies in that placement",
                    self.body_name(kept.body)
                ));
            }
        }
        for obstacle in &settings.obstacles {
            let path = self.simulation_body_path(obstacle);
            if study
                .bodies
                .iter()
                .any(|b| b.body == obstacle.body && self.simulation_body_path(b) == path)
            {
                return Err(format!(
                    "{name}: obstacle {} is one of the study's bodies in the same placement: keep it out of the study",
                    self.body_name(obstacle.body)
                ));
            }
        }
        Ok(())
    }

    /// The obstacles of a topology study with their shapes' versions and
    /// placements.
    pub(super) fn topology_obstacle_versions(
        &self,
        study: &SimulationStudy,
    ) -> Vec<(BodyUid, u128, Transform)> {
        if study.kind != StudyKind::Topology {
            return Vec::new();
        }
        study
            .topology
            .obstacles
            .iter()
            .map(|obstacle| {
                (
                    obstacle.body,
                    self.body_version(obstacle.body).unwrap_or(0),
                    self.simulation_body_placement(obstacle),
                )
            })
            .collect()
    }

    /// Makes a topology study's optimised shape a solid body of the
    /// design: its current results' iso-surface at `threshold` (the
    /// study's when none) smoothed by `smoothing` steps (the study's when
    /// none) added as a mesh body and converted to a solid (Convert Mesh,
    /// Faceted solid), as one undo step. Refused in words without current
    /// results, with an empty shape, or when the conversion fails.
    pub fn make_topology_body(
        &mut self,
        name: &str,
        threshold: Option<f64>,
        smoothing: Option<usize>,
    ) -> Result<TopologyBody, ModelError> {
        let study = self.simulation_study(name)?.clone();
        if study.kind != StudyKind::Topology {
            return Err(invalid(format!("{name} is not a topology optimization")));
        }
        let key = self.simulation_key(name)?;
        let results = self
            .simulation_results(name)
            .filter(|r| r.key == key)
            .ok_or_else(|| invalid(format!("{name} has no current results: solve it first")))?;
        let result = results
            .topology
            .as_ref()
            .ok_or_else(|| invalid(format!("{name}'s results have no optimized shape")))?;
        let threshold = threshold.unwrap_or(study.topology.threshold);
        if !(threshold.is_finite() && threshold > 0.0 && threshold < 1.0) {
            return Err(invalid("the threshold must be between 0 and 1"));
        }
        let smoothing = smoothing.unwrap_or(study.topology.smoothing);
        if smoothing > MAX_SMOOTHING {
            return Err(invalid(format!(
                "the shape takes at most {MAX_SMOOTHING} smoothing steps"
            )));
        }
        let shape = shape_of(result, threshold, smoothing);
        if shape.triangles.is_empty() {
            return Err(invalid(format!(
                "{name}: no material lies above the threshold {threshold}"
            )));
        }
        let volume = shape.volume();
        let mesh = self
            .kernel()
            .triangle_body(&shape.points, &shape.triangles)
            .map_err(|e| invalid(format!("{name}: the shape's mesh body: {e}")))?;
        let depth = self.undo_depth();
        let label = format!("Make Body from {name}");
        let input = BaseInput {
            name: Some(format!("{name} Shape")),
            source: Some(name.to_owned()),
            ..BaseInput::new(vec![ImportBody {
                name: Some(format!("{name} Mesh")),
                color: None,
                shape: mesh,
                face_colors: Vec::new(),
            }])
        };
        // Vertices welded within a thousandth of a voxel.
        let tolerance = (result.grid.size * 1e-3).clamp(MIN_TOLERANCE, MAX_TOLERANCE);
        // Nothing stays of the command when a step of it fails.
        let (imported, converted) = self.taken_back_if_failed(|doc| {
            let mut added = doc.add_base_features(&label, vec![input])?;
            let imported = added.remove(0);
            let mesh_body =
                imported.bodies.first().map(|b| b.uid).ok_or_else(|| {
                    invalid(format!("{name}: the shape's mesh body was not kept"))
                })?;
            let convert = FeatureDef::<ValueInput>::MeshConvert(MeshConvertDef {
                body: mesh_body,
                tolerance: ValueInput::Number(tolerance),
                mode: ConvertMode::Faceted,
                angle: None,
            });
            let converted = doc
                .add_feature(&convert, Some(&format!("{name} Body")))
                .map_err(|e| match e {
                    // A cancel says nothing about the shape.
                    ModelError::Cancelled => e,
                    e => invalid(format!("{name}: the shape cannot be made a solid: {e}")),
                })?;
            doc.merge_undo(depth, &label);
            Ok::<_, ModelError>((imported, converted))
        })?;
        let body = BodyUid::new(converted.uid, 0);
        Ok(TopologyBody {
            mesh_feature: imported.feature.name,
            feature: converted.name,
            body,
            body_name: self.body_name(body),
            triangles: shape.triangles.len(),
            volume,
            dropped: shape.dropped,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mitcad_fea::store::StoredResults;
    use mitcad_fea::topology::{Role, TopologyResult, TopologyStatus, UpdateMethod, VoxelGrid};
    use mitcad_fea::{Mesh, Method, StaticSolution};
    use serde_json::json;

    use crate::Document;
    use crate::SimulationResults;
    use crate::monitor::RecomputeMonitor;
    use crate::simulation::StudyBody;
    use crate::test_support::{block, cancelled_leaves_redo, fails_and_leaves_redo, undo_a_step};
    use crate::testing::MockKernel;

    /// The block with the topology study Arm and results made up here (the
    /// optimiser is tested in `core/fea`): a cube of 4 x 4 x 4 full voxels.
    fn optimised() -> Document<MockKernel> {
        let block = block();
        let mut doc = block.doc;
        let study = json!({"name": "Arm", "kind": "topology", "bodies": [{"body": block.body}]});
        doc.add_simulation_study(serde_json::from_value(study).unwrap())
            .unwrap();
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 2.5,
            cells: [4; 3],
        };
        let results = StoredResults {
            key: doc.simulation_key("Arm").unwrap(),
            mesh: Mesh::default(),
            bodies: vec!["Body1".to_owned()],
            mesh_info: String::new(),
            solution: StaticSolution {
                cases: Vec::new(),
                method: Method::Direct,
                dofs: 0,
                memory: 0,
                device: String::new(),
                gpu_full: None,
            },
            eigen: None,
            thermal: None,
            nonlinear: None,
            contact: None,
            structural: None,
            topology: Some(TopologyResult {
                grid,
                roles: vec![Role::Design; 64],
                density: vec![1.0; 64],
                history: Vec::new(),
                status: TopologyStatus::Converged,
                update: UpdateMethod::OptimalityCriteria,
                penalty: 3.0,
                design_volume: 1000.0,
                target: 0.3,
                verification: None,
                anchors: vec![0],
                stress_limit: None,
                lightest: None,
            }),
            printed: None,
            vibration: None,
            impact: None,
        };
        let id = doc.simulation_study("Arm").unwrap().identity.id();
        doc.side_cache::<SimulationResults>()
            .put(id, Arc::new(results));
        doc
    }

    /// The obstacles' surfaces are made in the job (mitcad#6426), as the
    /// kernel gives them, and a cancel stops them.
    #[test]
    fn obstacles_are_read_in_the_job() {
        let mut doc = optimised();
        let wall: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [50, 0], "length": 5, "width": 5, "height": 5, "operation": "new_body"
        }))
        .unwrap();
        doc.add_feature(&wall, None).unwrap();
        let mut study = doc.simulation_study("Arm").unwrap().clone();
        study.topology.obstacles = vec![StudyBody {
            body: doc.bodies().last().unwrap().uid,
            occurrence: Default::default(),
        }];
        doc.kernel().mesh_tolerances.borrow_mut().clear();
        let read = |doc: &Document<MockKernel>| doc.topology_inputs(&study).unwrap().1.unwrap();
        let surfaces = read(&doc)(&Arc::new(RecomputeMonitor::new())).unwrap();
        assert_eq!(surfaces.len(), 1);
        assert_eq!(surfaces[0].len(), 12);
        assert!(doc.kernel().mesh_tolerances.borrow().is_empty());

        doc.kernel().meshes_wait_for_cancel.set(true);
        let read = read(&doc);
        let monitor = Arc::new(RecomputeMonitor::new());
        let said = std::thread::scope(|scope| {
            let running = scope.spawn(|| read(&monitor));
            std::thread::sleep(std::time::Duration::from_millis(20));
            monitor.cancel();
            running.join().unwrap()
        });
        assert_eq!(said.unwrap_err(), "the analysis was canceled");
    }

    /// Make Body whose mesh cannot be made a solid: the mesh body's step
    /// goes, not kept for Redo, which offers the user's step
    /// (mitcad#6792).
    #[test]
    fn make_body_that_fails_leaves_redo() {
        let mut doc = optimised();
        undo_a_step(&mut doc);
        doc.kernel().fail.borrow_mut().insert("boundary_body");
        let error =
            fails_and_leaves_redo(&mut doc, |doc| doc.make_topology_body("Arm", None, None));
        assert!(
            error.starts_with("Arm: the shape cannot be made a solid"),
            "{error}"
        );
    }

    /// Cancelled between the mesh body and its conversion: the mesh body
    /// goes, though the monitor is cancelled (mitcad#6792).
    #[test]
    fn make_body_that_is_cancelled_leaves_redo() {
        cancelled_leaves_redo(1, optimised, |doc| {
            doc.make_topology_body("Arm", None, None)
        });
    }
}
