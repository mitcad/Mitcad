// SPDX-License-Identifier: MIT
//! Topology studies in the document (mitcad#1335 section 13, mitcad#3281;
//! the study's data in `crate::simulation::topology`): the closed surfaces
//! of their obstacles for the solve, the obstacles' versions in the
//! results' key, and Make Body: the optimised shape (the densities'
//! iso-surface, smoothed) added as a mesh body and turned into a solid by
//! Convert Mesh's Faceted solid (mitcad#1082), which hides the mesh body;
//! one undo step. A conversion that fails is refused with its reason and
//! nothing changes.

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

impl<K: Kernel> Document<K> {
    /// A topology study's obstacles' closed surfaces, each where its
    /// occurrence places it in the design as the study's bodies are
    /// (mitcad#4810), and its kept bodies in their placements; none for
    /// another kind of study. Refused in words for an obstacle that is
    /// gone, cannot be placed or triangulated, or lies where a body the
    /// study analyses lies.
    pub(super) fn topology_inputs(
        &self,
        study: &SimulationStudy,
    ) -> Result<Option<TopologyInputs>, ModelError> {
        if study.kind != StudyKind::Topology {
            return Ok(None);
        }
        self.check_topology_placements(study).map_err(invalid)?;
        let tolerance = MeshTolerance {
            deviation: 0.05,
            angle: 0.3,
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut obstacles = Vec::with_capacity(study.topology.obstacles.len());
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
            let mesh = self
                .kernel()
                .triangle_mesh(&shape, &tolerance)
                .map_err(|e| invalid(format!("obstacle {name} cannot be triangulated: {e}")))?;
            obstacles.push(
                mesh.triangles
                    .iter()
                    .map(|t| t.map(|v| mesh.vertices[v as usize]))
                    .collect(),
            );
        }
        let kept_bodies = study
            .topology
            .kept_indices(study, &|body| self.simulation_body_path(body));
        Ok(Some(TopologyInputs {
            obstacles,
            kept_bodies: Some(kept_bodies),
        }))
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
            return Err(invalid(format!("{name} is not a topology study")));
        }
        let key = self.simulation_key(name)?;
        let results = self
            .simulation_results(name)
            .filter(|r| r.key == key)
            .ok_or_else(|| invalid(format!("{name} has no current results: solve it first")))?;
        let result = results
            .topology
            .as_ref()
            .ok_or_else(|| invalid(format!("{name}'s results have no optimised shape")))?;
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
        let mut added = self.add_base_features(&label, vec![input])?;
        let imported = added.remove(0);
        let mesh_body = imported
            .bodies
            .first()
            .map(|b| b.uid)
            .ok_or_else(|| invalid(format!("{name}: the shape's mesh body was not kept")))?;
        // Vertices welded within a thousandth of a voxel.
        let tolerance = (result.grid.size * 1e-3).clamp(MIN_TOLERANCE, MAX_TOLERANCE);
        let convert = FeatureDef::<ValueInput>::MeshConvert(MeshConvertDef {
            body: mesh_body,
            tolerance: ValueInput::Number(tolerance),
            mode: ConvertMode::Faceted,
            angle: None,
        });
        let converted = match self.add_feature(&convert, Some(&format!("{name} Body"))) {
            Ok(converted) => converted,
            Err(e) => {
                // Nothing stays of the command.
                let _ = self.try_undo();
                return Err(invalid(format!(
                    "{name}: the shape cannot be made a solid: {e}"
                )));
            }
        };
        self.merge_undo(depth, &label);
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
