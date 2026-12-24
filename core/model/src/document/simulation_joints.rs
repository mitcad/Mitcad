// SPDX-License-Identifier: MIT
//! What a study's beams and shells take from the design besides their
//! bodies' surfaces (mitcad#4809; reference/simulation.md "Simulation studies: BUILD
//! joints, sheet metal shells and member diagrams"): the joints BUILD placed
//! its parts with, between the study's bodies, each rigid, pinned or
//! sliding by the motions it leaves free; and a sheet metal body's
//! mid-surface from its sheet metal model (its Sheet Rules' thickness, its
//! panels' planes and its bends' axes) where the study places the body.

use mitcad_vec3 as v3;

use super::Document;
use crate::features::FeatureDef;
use crate::features::joint::{JointDef, JointOrigin};
use crate::ids::ComponentUid;
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::simulation::structural::{
    Connection, Idealisation, SheetMidSurface, StudyJoint, idealisation_of,
};
use crate::simulation::{SimulationStudy, StudyBody};

/// How a joint joins its two parts, by the motions it leaves free: none
/// (each motion of its kind driven to a value, as BUILD places its parts)
/// rigid, turns only pinned, a slide sliding.
fn connection_of<P>(def: &JointDef<P>) -> Connection {
    let free: Vec<_> = def
        .kind
        .motions(def.slide_axis)
        .into_iter()
        .filter(|motion| !def.position.contains_key(motion))
        .collect();
    if free.is_empty() {
        Connection::Rigid
    } else if free.iter().all(|motion| motion.is_rotation()) {
        Connection::Pinned
    } else {
        Connection::Sliding
    }
}

impl<K: Kernel> Document<K> {
    /// The joints of BUILD between a study's bodies (mitcad#4809): for each
    /// BUILD part placed by a joint, every pair of a study body of that
    /// part and a study body of the part the joint places it on.
    pub fn simulation_build_joints(&self, study: &SimulationStudy) -> Vec<StudyJoint> {
        let state = self.state();
        let components: Vec<Option<ComponentUid>> = study
            .bodies
            .iter()
            .map(|b| self.body_component(b.body))
            .collect();
        let mut out = Vec::new();
        for component in &state.assembly.components {
            let Some(joint) = component.build.as_ref().and_then(|record| record.joint) else {
                continue;
            };
            let Some(entry) = self.feature(joint).filter(|e| !e.suppressed) else {
                continue;
            };
            let FeatureDef::Joint(def) = &entry.def else {
                continue;
            };
            let side = |origin: &JointOrigin| -> Option<ComponentUid> {
                if origin.occurrence.is_empty() {
                    Some(entry.component)
                } else {
                    path_component(&state.assembly, entry.component, &origin.occurrence.0).ok()
                }
            };
            let (Some(a), Some(b)) = (side(&def.a), side(&def.b)) else {
                continue;
            };
            let other = if a == component.uid {
                b
            } else if b == component.uid {
                a
            } else {
                continue;
            };
            let connection = connection_of(def);
            for (i, placed) in components.iter().enumerate() {
                if *placed != Some(component.uid) {
                    continue;
                }
                for (j, target) in components.iter().enumerate() {
                    if i != j && *target == Some(other) {
                        out.push(StudyJoint {
                            bodies: [i, j],
                            joint: entry.name.clone(),
                            connection,
                        });
                    }
                }
            }
        }
        out
    }

    /// Each study body's sheet metal mid-surface (mitcad#4809), in the
    /// study's order: a body the study models as a shell that is sheet
    /// metal has its sheet metal model's thickness, panels and bends where
    /// the study places it; others none.
    pub fn simulation_sheet_mid_surfaces(
        &self,
        study: &SimulationStudy,
    ) -> Vec<Option<SheetMidSurface>> {
        study
            .bodies
            .iter()
            .map(|body| match idealisation_of(study, body.body) {
                Some(Idealisation::Shell { .. }) => self.sheet_mid_surface(body),
                _ => None,
            })
            .collect()
    }

    /// A study body's sheet metal mid-surface, when it is a sheet metal
    /// body with its Sheet Rules.
    fn sheet_mid_surface(&self, body: &StudyBody) -> Option<SheetMidSurface> {
        if !self.is_sheet_metal_body(body.body) {
            return None;
        }
        let result = self.last_result();
        let state = &result.sheets.get(&body.body)?.value;
        let thickness = result.sheet_rules.get(&state.rules)?.value.thickness;
        if !(thickness.is_finite() && thickness > 0.0) {
            return None;
        }
        let placed = state.transformed(&self.simulation_body_placement(body));
        let panels = placed
            .panels
            .iter()
            .filter_map(|panel| {
                let normal = v3::unit(v3::cross(panel.frame.x_axis, panel.frame.y_axis))?;
                Some((panel.frame.origin, normal))
            })
            .collect();
        let bends = placed
            .bends
            .iter()
            .map(|bend| {
                let cylinder = &bend.folded_embedding;
                (cylinder.centre, cylinder.axis, cylinder.inside_radius)
            })
            .collect();
        Some(SheetMidSurface {
            thickness,
            panels,
            bends,
        })
    }
}
