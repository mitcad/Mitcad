// SPDX-License-Identifier: MIT
//! Axes that follow the design ([`crate::simulation::axis_reference`]): a
//! pin's, a moment's, a bearing load's or a rotation's axis worked out from
//! the face, axis or edge it was picked by, where the study has it now.
//!
//! Geometry that is gone is named by the study's check, which keeps the
//! study from being solved; an edit is refused for it only when it is the
//! edit's own item. An axis that is numbers only stays where it was typed:
//! the check notes one that is no longer its round faces' own, and a
//! rotation that cannot follow its bodies.

use mitcad_vec3 as v3;

use super::{Document, ModelError, invalid};
use crate::datum::SurfaceGeometry;
use crate::kernel::Kernel;
use crate::notice::FeatureError;
use crate::simulation::axis_reference::{
    AxisReference, load_axis, load_axis_mut, support_axis, support_axis_mut,
};
use crate::simulation::{AxisSpec, Entities, LoadSpec, SimulationStudy};

/// How far a pin's or a bearing load's axis may lie from its faces' own
/// (mm) and lean from it (the sine) before the check says so: beyond what
/// typed numbers round away.
const APART: f64 = 0.01;
const LEANING: f64 = 1e-3;

/// Whether a study has an axis taken from geometry.
pub(super) fn has_axis_references(study: &SimulationStudy) -> bool {
    study.supports.iter().any(|s| s.axis_reference.is_some())
        || study.loads.iter().any(|l| l.axis_reference.is_some())
}

impl<K: Kernel> Document<K> {
    /// Where the axis of `by` is in the design: through the occurrence it
    /// was picked in, else where the study has its body.
    pub(super) fn simulation_axis(
        &self,
        study: &SimulationStudy,
        by: &AxisReference,
    ) -> Result<AxisSpec, String> {
        let path = if by.occurrence.is_empty() {
            self.direction_placement(study, &by.reference)
        } else {
            by.occurrence.clone()
        };
        self.analysis_axis(&by.reference, Some(&path))
            .map(|axis| AxisSpec {
                origin: axis.origin,
                direction: axis.direction,
            })
            .map_err(|e| FeatureError::from_text(&e).message)
    }

    /// Places the axes `study` takes from geometry and drops the geometry.
    /// One that cannot be worked out is left as it is (the check names it,
    /// and the solve refuses through the check).
    pub fn place_simulation_axes(&self, study: &mut SimulationStudy) {
        for i in 0..study.supports.len() {
            let found = study.supports[i].axis_reference.as_ref();
            if let Some(Ok(placed)) = found.map(|by| self.simulation_axis(study, by)) {
                let support = &mut study.supports[i];
                if let Some(axis) = support_axis_mut(&mut support.kind) {
                    *axis = placed;
                }
                support.axis_reference = None;
            }
        }
        for i in 0..study.loads.len() {
            let found = study.loads[i].axis_reference.as_ref();
            if let Some(Ok(placed)) = found.map(|by| self.simulation_axis(study, by)) {
                let load = &mut study.loads[i];
                if let Some(axis) = load_axis_mut(&mut load.kind) {
                    *axis = placed;
                }
                load.axis_reference = None;
            }
        }
    }

    fn axis_problem(
        &self,
        study: &SimulationStudy,
        owner: &str,
        name: &str,
        by: Option<&AxisReference>,
    ) -> Option<String> {
        let why = self.simulation_axis(study, by?).err()?;
        Some(format!("{owner} {name}: its axis: {why}"))
    }

    /// Each axis whose geometry cannot be worked out, in words
    /// (`load Spin: its axis: ...`).
    pub(super) fn simulation_axis_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let supports = study.supports.iter().filter_map(|support| {
            self.axis_problem(
                study,
                "support",
                &support.name,
                support.axis_reference.as_ref(),
            )
        });
        let loads = study.loads.iter().filter_map(|load| {
            self.axis_problem(study, "load", &load.name, load.axis_reference.as_ref())
        });
        supports.chain(loads).collect()
    }

    /// Refuses a study with an axis on geometry that gives none, of the
    /// items the edit changed (`before` the study as it was, none for a new
    /// one).
    pub(super) fn check_simulation_axes(
        &self,
        study: &SimulationStudy,
        before: Option<&SimulationStudy>,
    ) -> Result<(), ModelError> {
        let known_support = |by: &Option<AxisReference>| {
            before.is_some_and(|b| b.supports.iter().any(|old| old.axis_reference == *by))
        };
        let known_load = |by: &Option<AxisReference>| {
            before.is_some_and(|b| b.loads.iter().any(|old| old.axis_reference == *by))
        };
        let supports = study
            .supports
            .iter()
            .filter(|s| !known_support(&s.axis_reference))
            .map(|s| ("support", &s.name, s.axis_reference.as_ref()));
        let loads = study
            .loads
            .iter()
            .filter(|l| !known_load(&l.axis_reference))
            .map(|l| ("load", &l.name, l.axis_reference.as_ref()));
        for (owner, name, by) in supports.chain(loads) {
            if let Some(problem) = self.axis_problem(study, owner, name, by) {
                return Err(invalid(format!("{}: {problem}", study.name)));
            }
        }
        Ok(())
    }

    /// What the check says of axes that are numbers only: a pin's or a
    /// bearing load's that is not the axis of its round faces any more, and
    /// a rotation's, which stays when its bodies move.
    pub(super) fn simulation_axis_notes(&self, study: &SimulationStudy) -> Vec<String> {
        // The axes in the design's own coordinates.
        let placed = self.simulation_study_in_design(study);
        let mut notes = Vec::new();
        for (support, own) in study.supports.iter().zip(&placed.supports) {
            if support.axis_reference.is_none()
                && let Some(axis) = support_axis(&own.kind)
                && self.is_off_its_faces(study, &own.at, axis)
            {
                notes.push(format!(
                    "support {}: its axis is not the axis of its faces; edit it and pick the axis again",
                    support.name
                ));
            }
        }
        for (load, own) in study.loads.iter().zip(&placed.loads) {
            if load.axis_reference.is_some() {
                continue;
            }
            match (&own.kind, load_axis(&own.kind)) {
                (LoadSpec::Rotation { .. }, _) => notes.push(format!(
                    "load {}: its axis is a fixed line and does not follow the bodies when they move; edit it and pick the axis again",
                    load.name
                )),
                (LoadSpec::Bearing { .. }, Some(axis))
                    if self.is_off_its_faces(study, &own.at, axis) =>
                {
                    notes.push(format!(
                        "load {}: its axis is not the axis of its faces; edit it and pick the axis again",
                        load.name
                    ));
                }
                _ => {}
            }
        }
        notes
    }

    /// Whether `at` names cylindrical faces of the study's bodies and
    /// `axis` is the axis of none of them.
    fn is_off_its_faces(&self, study: &SimulationStudy, at: &Entities, axis: &AxisSpec) -> bool {
        let Some(along) = v3::unit(axis.direction) else {
            return false;
        };
        let mut round = false;
        for body in &study.bodies {
            let Some(shape) = self.body_shape(body.body) else {
                continue;
            };
            let placement = self.simulation_body_placement(body);
            for face in &at.faces {
                if !self.kernel().count_faces(shape, face).is_ok_and(|n| n > 0) {
                    continue;
                }
                let Ok(SurfaceGeometry::Cylinder {
                    origin, axis: own, ..
                }) = self.kernel().face_geometry(shape, face)
                else {
                    continue;
                };
                let Some(own) = v3::unit(placement.apply_vector(own)) else {
                    continue;
                };
                round = true;
                let from = v3::sub(placement.apply_point(origin), axis.origin);
                let apart = v3::norm(v3::cross(from, along));
                if apart <= APART && v3::norm(v3::cross(own, along)) <= LEANING {
                    return false;
                }
            }
        }
        round
    }
}
