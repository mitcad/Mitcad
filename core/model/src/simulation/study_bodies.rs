// SPDX-License-Identifier: MIT
//! Which body of its study each body of a study's results is. The mesh
//! numbers the solid bodies only: in a study with beams or shells its
//! numbers are not the study's, and a body taken out of the study or added
//! to it after the solve moves the study's. A body's material is found by
//! this, never by its place in the study's list.
//!
//! Kept with the mesh's information in the results
//! ([`StoredResults::mesh_info`]), so results from the cache have it too.

use mitcad_fea::store::StoredResults;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::StudyBody;

/// The key in the mesh's information.
const KEY: &str = "study_bodies";

/// The study's bodies in the results' order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyBodies {
    /// By the mesh's body numbers.
    #[serde(default)]
    pub solids: Vec<StudyBody>,
    /// By the results' members (beams) and shells.
    #[serde(default)]
    pub members: Vec<StudyBody>,
    #[serde(default)]
    pub shells: Vec<StudyBody>,
}

impl StudyBodies {
    /// Those the results name; none when they name none.
    pub fn of(results: &StoredResults) -> Option<Self> {
        let mut info: Value = serde_json::from_str(&results.mesh_info).ok()?;
        serde_json::from_value(info.get_mut(KEY)?.take()).ok()
    }

    /// Names them in the results.
    pub fn write(&self, results: &mut StoredResults) {
        let mut info: Value =
            serde_json::from_str(&results.mesh_info).unwrap_or_else(|_| json!({}));
        info[KEY] = json!(self);
        results.mesh_info = info.to_string();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::structural::Idealisation;
    use super::super::tests::{FACES, body_input, box_analysis, steel};
    use super::super::{SimulationStudy, StudyKind};
    use super::*;
    use crate::document::{JobBody, SimulationResults, SimulationSolveJob};

    /// A beam listed before the solid it stands on: the mesh's one body is
    /// the study's second.
    #[test]
    fn a_beam_listed_first_does_not_take_the_solids_place() {
        let study: SimulationStudy = serde_json::from_value(json!({
            "name": "Rail",
            "bodies": [{"body": "F2.b0"}, {"body": "F1.b0"}],
            "supports": [{"name": "Floor", "faces": ["F1:left"], "type": "fixed"}],
            "loads": [{"name": "Tip", "faces": ["F2:right"], "type": "force",
                       "force": [0.0, 0.0, -1000.0]}],
            "idealisations": [{"body": "F2.b0", "as": "beam"}]
        }))
        .unwrap();
        assert_eq!(study.kind, StudyKind::Static);
        assert!(matches!(
            study.idealisations[0].kind,
            Idealisation::Beam { .. }
        ));
        let mut rail = box_analysis([1000.0, 20.0, 20.0], 100.0);
        for p in &mut rail.surface.triangulation.points {
            for (value, offset) in p.iter_mut().zip([100.0, 10.0, 10.0]) {
                *value += offset;
            }
        }
        for surface in &mut rail.surface.surfaces {
            if let mitcad_tetmesh::FaceSurface::Plane { point, .. } = surface {
                for (value, offset) in point.iter_mut().zip([100.0, 10.0, 10.0]) {
                    *value += offset;
                }
            }
        }
        rail.faces = FACES
            .iter()
            .map(|f| vec![f.replace("F1", "F2").parse().unwrap()])
            .collect();
        rail.edges.clear();
        let bodies = vec![
            JobBody::ToMesh {
                name: "Rail".to_owned(),
                material: steel(),
                body: Box::new(rail),
                kept: None,
            },
            JobBody::Meshed(Box::new(body_input("Foot", [100.0, 40.0, 40.0]))),
        ];
        let listed = study.bodies.clone();
        let job = SimulationSolveJob::with_bodies(
            study,
            "key".to_owned(),
            bodies,
            None,
            Arc::new(SimulationResults::default()),
        );
        let results = job.run().expect("solves").results;
        assert_eq!(results.bodies, ["Foot"]);
        assert_eq!(
            StudyBodies::of(&results),
            Some(StudyBodies {
                solids: vec![listed[1].clone()],
                members: vec![listed[0].clone()],
                shells: Vec::new(),
            })
        );
    }
}
