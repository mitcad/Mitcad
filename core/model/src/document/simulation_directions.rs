// SPDX-License-Identifier: MIT
//! Loads that point by the design's geometry (mitcad#6149,
//! [`crate::simulation::load_direction`]): the normal of the load's own
//! faces where the study has their body, or a picked edge's, axis' or flat
//! face's direction, worked out on the design as it is now.
//!
//! Geometry that is gone, or that gives no one direction, is named by the
//! study's check, which keeps the study from being solved; an edit is
//! refused for it only when it is the edit's own load, so that the rest of
//! a study can still be changed.

use mitcad_vec3::{self as v3, Vec3};

use super::{Document, ModelError, invalid};
use crate::datum::SurfaceGeometry;
use crate::features::{GeomRef, OccurrencePath};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::notice::FeatureError;
use crate::simulation::load_direction::{LoadDirection, along_normals, pointed};
use crate::simulation::{LoadSpec, SimulationStudy, StudyLoad};

/// Why a load's direction cannot be worked out.
enum Unknown {
    /// One of the load's own faces is gone, which the study's check tells
    /// of the load whatever its direction.
    OwnFace,
    /// In words.
    Because(String),
}

impl<K: Kernel> Document<K> {
    /// The unit vector a load of `study` points along, or why there is
    /// none; None when its force is given by its own components.
    fn load_direction(
        &self,
        study: &SimulationStudy,
        load: &StudyLoad,
    ) -> Option<Result<Vec3, Unknown>> {
        let direction = match load.direction.as_ref()? {
            LoadDirection::Normal { flip } => self.normal_of_faces(study, load, *flip),
            LoadDirection::Along {
                reference,
                occurrence,
                flip,
            } => self
                .direction_along(study, reference, occurrence)
                .map(|along| if *flip { v3::scale(along, -1.0) } else { along })
                .map_err(|e| Unknown::Because(FeatureError::from_text(&e).message)),
        };
        // A bearing pushes across its axis.
        if let (Ok(along), LoadSpec::Bearing { axis, .. }) = (&direction, &load.kind)
            && let Some(axis) = v3::unit(
                load.axis_reference
                    .as_ref()
                    .and_then(|by| self.simulation_axis(study, by).ok())
                    .map_or(axis.direction, |axis| axis.direction),
            )
            && v3::dot(*along, axis).abs() > 1e-6
        {
            return Some(Err(Unknown::Because(
                "it does not run straight across the bearing's axis".to_owned(),
            )));
        }
        Some(direction)
    }

    /// The direction of a force straight into its flat faces, where the
    /// study's bodies are placed.
    fn normal_of_faces(
        &self,
        study: &SimulationStudy,
        load: &StudyLoad,
        flip: bool,
    ) -> Result<Vec3, Unknown> {
        let mut normals = Vec::new();
        // A force on an area that names no faces acts on those it lies on
        // (mitcad#6151); the check tells of an area off them.
        let faces = if load.at.faces.is_empty() && load.area.is_some() {
            self.faces_under_area(study, load)
        } else {
            load.at.faces.clone()
        };
        if faces.is_empty() {
            return Err(Unknown::OwnFace);
        }
        for face in &faces {
            let mut found = false;
            for body in &study.bodies {
                let Some(shape) = self.body_shape(body.body) else {
                    continue;
                };
                if !self.kernel().count_faces(shape, face).is_ok_and(|n| n > 0) {
                    continue;
                }
                found = true;
                let surface = self.kernel().face_geometry(shape, face).map_err(|e| {
                    Unknown::Because(FeatureError::from_text(&e.to_string()).message)
                })?;
                let SurfaceGeometry::Plane { normal, .. } = surface else {
                    return Err(Unknown::Because(
                        "a curved face has no single normal; use a pressure on it instead"
                            .to_owned(),
                    ));
                };
                let placed = self.simulation_body_placement(body).apply_vector(normal);
                normals.push(
                    v3::unit(placed)
                        .ok_or_else(|| Unknown::Because("its face has no normal".to_owned()))?,
                );
            }
            if !found {
                return Err(Unknown::OwnFace);
            }
        }
        along_normals(&normals, flip).map_err(Unknown::Because)
    }

    /// The direction of a picked reference in the design: through the
    /// occurrence it was picked in, else where the study has its body, else
    /// its component's first placement.
    fn direction_along(
        &self,
        study: &SimulationStudy,
        reference: &GeomRef,
        occurrence: &OccurrencePath,
    ) -> Result<Vec3, String> {
        let path = if occurrence.is_empty() {
            self.direction_placement(study, reference)
        } else {
            occurrence.clone()
        };
        let straight = self.pull_direction(reference, Some(&path));
        match (straight, reference) {
            // A round face points along its axis.
            (Err(flat), GeomRef::Face { .. }) => self
                .analysis_axis(reference, Some(&path))
                .map(|axis| axis.direction)
                .map_err(|_| flat),
            (straight, _) => straight,
        }
    }

    /// Where a reference picked without an occurrence is taken to be.
    pub(super) fn direction_placement(
        &self,
        study: &SimulationStudy,
        reference: &GeomRef,
    ) -> OccurrencePath {
        let owner = match reference {
            GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } => {
                if let Some(own) = study.bodies.iter().find(|b| b.body == *body)
                    && !own.occurrence.is_empty()
                {
                    return own.occurrence.clone();
                }
                self.body_component(*body)
            }
            GeomRef::Datum(uid) | GeomRef::SketchCurves { sketch: uid, .. } => {
                self.feature(*uid).map(|f| f.component)
            }
            _ => None,
        };
        let placed = owner
            .filter(|owner| *owner != ComponentUid::ROOT)
            .and_then(|owner| self.assembly().paths_to(owner).into_iter().next());
        OccurrencePath(placed.unwrap_or_default())
    }

    /// Points `study`'s loads by their geometry and drops the directions.
    /// One that cannot be worked out is left as it is (the check names it,
    /// and the solve refuses through the check).
    pub(super) fn point_simulation_loads(&self, study: &mut SimulationStudy) {
        for i in 0..study.loads.len() {
            let direction = self.load_direction(study, &study.loads[i]);
            if let Some(Ok(along)) = direction {
                let load = &mut study.loads[i];
                load.kind = pointed(&load.kind, along);
                load.direction = None;
            }
        }
    }

    /// Each load whose direction cannot be worked out, in words
    /// (`load Tip: its direction: ...`).
    pub(super) fn simulation_direction_problems(&self, study: &SimulationStudy) -> Vec<String> {
        study
            .loads
            .iter()
            .filter_map(|load| self.direction_problem(study, load))
            .collect()
    }

    fn direction_problem(&self, study: &SimulationStudy, load: &StudyLoad) -> Option<String> {
        match self.load_direction(study, load)? {
            Err(Unknown::Because(why)) => Some(format!("load {}: its direction: {why}", load.name)),
            Ok(_) | Err(Unknown::OwnFace) => None,
        }
    }

    /// Refuses a study whose loads point nowhere, of those the edit changed
    /// (`before` the study as it was, none for a new one).
    pub(super) fn check_simulation_directions(
        &self,
        study: &SimulationStudy,
        before: Option<&SimulationStudy>,
    ) -> Result<(), ModelError> {
        for load in &study.loads {
            let kept = before.is_some_and(|before| {
                before.loads.iter().any(|old| {
                    old.at == load.at
                        && old.kind == load.kind
                        && old.direction == load.direction
                        && old.axis_reference == load.axis_reference
                        && old.area == load.area
                })
            });
            if !kept && let Some(problem) = self.direction_problem(study, load) {
                return Err(invalid(format!("{}: {problem}", study.name)));
            }
        }
        Ok(())
    }
}
