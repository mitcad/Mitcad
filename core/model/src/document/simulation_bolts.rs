// SPDX-License-Identifier: MIT
//! The bolts of a simulation study resolved on the design (mitcad#3278; the
//! rows in `crate::simulation::bolts`): a bolt body's pretension section,
//! when the study does not give it, in the middle of the body's longest
//! outer cylindrical face (its shank), across that face's axis; a bolt
//! connector's Young's modulus and thermal expansion from its material (a
//! material of the design, else steel). What cannot be resolved is a problem
//! of the study's check, in words.

use mitcad_fea::contact_analysis::PRELOAD_CASE;

use super::Document;
use crate::kernel::Kernel;
use crate::simulation::bolt_finder::BoltSource;
use crate::simulation::bolts::{
    BoltResolution, BoltSpec, STEEL_EXPANSION, STEEL_YOUNGS_MODULUS, placed_more_than_once,
    shared_ends, wider_than_a_head,
};
use crate::simulation::thermal::expansion_of;
use crate::simulation::{AxisSpec, SimulationStudy, StudyBody, StudyKind};
use crate::topo::FaceName;

impl<K: Kernel> Document<K> {
    /// The study with each bolt's resolution set, and what keeps a bolt
    /// from being resolved, in words.
    pub(super) fn resolve_simulation_bolts(
        &self,
        study: &SimulationStudy,
    ) -> (SimulationStudy, Vec<String>) {
        let mut resolved = study.clone();
        let mut problems = shared_ends(study);
        // Its results would be taken for the bolts' tightening alone.
        if study.bolts.iter().any(|b| !b.suppressed)
            && study.load_cases.iter().any(|c| c.name == PRELOAD_CASE)
        {
            problems.push(format!(
                "load case {PRELOAD_CASE} has the name of the bolts' own case: rename it"
            ));
        }
        for bolt in resolved.bolts.iter_mut().filter(|b| !b.suppressed) {
            let label = bolt.name.clone();
            match &bolt.kind {
                BoltSpec::Body {
                    body,
                    occurrence,
                    section,
                } => {
                    let section = match section {
                        Some(section) => Some(*section),
                        None => {
                            // On its own placement of the body (mitcad#3896);
                            // a placement the study lacks is refused by the
                            // study's own check.
                            let found = study
                                .body_index(*body, occurrence)
                                .ok()
                                .and_then(|index| self.shank_section(&study.bodies[index]));
                            if found.is_none() {
                                problems.push(format!(
                                    "bolt {label}: its body has no round shank to place the pretension section on; give the section"
                                ));
                            }
                            found
                        }
                    };
                    bolt.resolved = Some(BoltResolution {
                        section,
                        ..BoltResolution::default()
                    });
                }
                BoltSpec::Connector { ends, material, .. } => {
                    let names: Vec<String> =
                        ends.iter().flatten().map(ToString::to_string).collect();
                    let twice = study.bodies.iter().find(|body| {
                        study.placements_of(body.body) > 1
                            && self
                                .body_shape(body.body)
                                .and_then(|shape| self.kernel().faces(shape).ok())
                                .is_some_and(|faces| {
                                    faces
                                        .iter()
                                        .any(|f| f.names.iter().any(|n| names.contains(n)))
                                })
                    });
                    if let Some(body) = twice {
                        problems.push(placed_more_than_once(&label, &self.body_name(body.body)));
                    }
                    let (modulus, expansion) = match material {
                        Some(id) => match self.material(id) {
                            Some(material) => {
                                let value = material.properties.youngs_modulus;
                                if value.is_none() {
                                    problems.push(format!(
                                        "bolt {label}: Young's modulus not given for {}",
                                        material.name
                                    ));
                                }
                                // It grows with its joint's heat.
                                let expansion = expansion_of(material);
                                if study.kind == StudyKind::ThermalStress
                                    && let Err(e) = &expansion
                                {
                                    problems.push(format!("bolt {label}: {e}"));
                                }
                                (value, expansion.ok())
                            }
                            None => {
                                problems.push(format!("bolt {label}: there is no material {id}"));
                                (None, None)
                            }
                        },
                        None => (Some(STEEL_YOUNGS_MODULUS), Some(STEEL_EXPANSION)),
                    };
                    bolt.resolved = Some(BoltResolution {
                        section: None,
                        youngs_modulus: modulus,
                        expansion,
                    });
                }
            }
        }
        (resolved, problems)
    }

    /// What the study's bolts do that the user may not expect, in words: a
    /// connector's end of flat faces larger than anything under a head is
    /// pressed all over; a library fastener's thread is stressed more than
    /// its plain shank shows.
    pub(super) fn simulation_bolt_notes(&self, study: &SimulationStudy) -> Vec<String> {
        if !matches!(study.kind, StudyKind::Static | StudyKind::ThermalStress) {
            return Vec::new();
        }
        let mut notes = Vec::new();
        for bolt in study.bolts.iter().filter(|b| !b.suppressed) {
            let BoltSpec::Connector { ends, diameter, .. } = &bolt.kind else {
                // A library fastener is modeled without its thread.
                if let Some(nominal) = &bolt.nominal
                    && nominal.source == BoltSource::Library
                {
                    notes.push(format!(
                        "bolt {} is modeled with a plain shank: in its thread the stress is {:.0} % higher than shown",
                        bolt.name,
                        100.0 * (nominal.thread_stress_ratio() - 1.0)
                    ));
                }
                continue;
            };
            let wide = ends.iter().any(|end| {
                let names: Vec<String> = end.iter().map(ToString::to_string).collect();
                let flat: f64 = study
                    .bodies
                    .iter()
                    .filter_map(|body| self.kernel().faces(self.body_shape(body.body)?).ok())
                    .flatten()
                    .filter(|f| f.surface == "plane" && f.names.iter().any(|n| names.contains(n)))
                    .map(|f| f.area)
                    .sum();
                wider_than_a_head(flat, *diameter)
            });
            if wide {
                notes.push(format!(
                    "bolt {} presses evenly on a whole face much larger than its head, so its share of the loads comes out far too small and the parts do not open beside it; pick its hole's wall instead",
                    bolt.name
                ));
            }
        }
        notes
    }

    /// The middle of a body's longest outer cylindrical face, across its
    /// axis: a bolt's shank. The body is taken as the study meshes it,
    /// placed in the design (mitcad#3883), in the study body's own placement
    /// (mitcad#3896).
    fn shank_section(&self, study_body: &StudyBody) -> Option<AxisSpec> {
        let placed = self.simulation_body_shape(study_body)?.ok()?;
        let shape: &K::Shape = &placed;
        let faces = self.kernel().faces(shape).ok()?;
        let mut best: Option<(f64, AxisSpec)> = None;
        for face in faces.iter().filter(|f| f.surface == "cylinder") {
            let Some(name) = face.names.iter().find_map(|n| n.parse::<FaceName>().ok()) else {
                continue;
            };
            let Ok(cylinder) = self.kernel().face_cylinder(shape, &name) else {
                continue;
            };
            if cylinder.internal || !(cylinder.length.is_finite() && cylinder.length > 0.0) {
                continue;
            }
            let axis = cylinder.axis;
            let length = axis.direction.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !(length.is_finite() && length > 0.0) {
                continue;
            }
            let direction = axis.direction.map(|v| v / length);
            let origin = [0, 1, 2].map(|k| axis.origin[k] + direction[k] * cylinder.length / 2.0);
            if best
                .as_ref()
                .is_none_or(|(longest, _)| cylinder.length > *longest)
            {
                best = Some((cylinder.length, AxisSpec { origin, direction }));
            }
        }
        best.map(|(_, section)| section)
    }
}
