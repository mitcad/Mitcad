// SPDX-License-Identifier: MIT
//! Contacts of a simulation study found on the design (mitcad#1335 section
//! 7.4; the rows in `crate::simulation::contacts`): the study's bodies'
//! faces triangulated finely, the faces of different bodies within the
//! study's contact tolerance of each other found (`mitcad_fea::contacts`),
//! and one row per pair of bodies that touch, its sides the faces of each.
//!
//! A study of several bodies finds its contacts when it is added and again
//! when its bodies or its contact tolerance change (unless its automatic
//! contacts are turned off); `find_simulation_contacts` finds them again on
//! request, after the design changed.

use std::collections::BTreeMap;

use mitcad_fea::contacts::{ContactSurface, detect};

use super::{Document, ModelError, invalid};
use crate::exchange::MeshTolerance;
use crate::kernel::Kernel;
use crate::simulation::SimulationStudy;
use crate::simulation::contacts::{StudyContact, merge_found};
use crate::topo::FaceName;

/// The faces are triangulated to within this share of the contact
/// tolerance (two triangulations of coincident faces then lie within the
/// tolerance's half of each other), at most this many millimetres apart.
const DEVIATION_SHARE: f64 = 0.25;
const DEVIATION_FLOOR: f64 = 0.001;
const DEVIATION_CEILING: f64 = 0.05;

impl<K: Kernel> Document<K> {
    /// The contacts found between the study's bodies as the design is now:
    /// per pair of bodies that touch (in the study's order), the named
    /// faces of the first that touch the second and those of the second.
    pub fn detect_simulation_contacts(
        &self,
        study: &SimulationStudy,
    ) -> Result<Vec<[Vec<FaceName>; 2]>, ModelError> {
        let name = &study.name;
        let deviation =
            (study.contact_tolerance * DEVIATION_SHARE).clamp(DEVIATION_FLOOR, DEVIATION_CEILING);
        let tolerance = MeshTolerance {
            deviation,
            angle: 10f64.to_radians(),
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut surfaces: Vec<ContactSurface> = Vec::new();
        let mut names: Vec<FaceName> = Vec::new();
        for (index, body) in study.bodies.iter().enumerate() {
            // Each placement of a body placed more than once on its own
            // (mitcad#3896): its faces found touching where it is.
            let body_name = self.simulation_body_label(study, body);
            // As the study meshes it: placed in the design (mitcad#3883).
            let placed = self
                .simulation_body_shape(body)
                .ok_or_else(|| invalid(format!("{name}: body {body_name} is gone")))?
                .map_err(|e| {
                    invalid(format!(
                        "{name}: body {body_name} cannot be placed where its component is: {e}"
                    ))
                })?;
            let shape: &K::Shape = &placed;
            let faces = self.kernel().faces(shape).map_err(|e| {
                invalid(format!(
                    "{name}: the faces of body {body_name} cannot be listed: {e}"
                ))
            })?;
            let meshes = self.kernel().face_meshes(shape, &tolerance).map_err(|e| {
                invalid(format!(
                    "{name}: the faces of body {body_name} cannot be triangulated: {e}"
                ))
            })?;
            let mut first = 0usize;
            for (face, count) in faces.iter().zip(&meshes.face_triangles) {
                let count = *count as usize;
                let range = first..(first + count).min(meshes.triangles.len());
                first += count;
                let Some(face_name) = face.names.iter().find_map(|n| n.parse::<FaceName>().ok())
                else {
                    continue;
                };
                let triangles = meshes.triangles[range]
                    .iter()
                    .filter_map(|t| {
                        let corner = |k: usize| meshes.vertices.get(t[k] as usize).copied();
                        Some([corner(0)?, corner(1)?, corner(2)?])
                    })
                    .collect();
                surfaces.push(ContactSurface {
                    body: index,
                    face: names.len() as u32,
                    triangles,
                });
                names.push(face_name);
            }
        }
        // Two triangulations each within `deviation` of the true faces.
        let found = detect(&surfaces, study.contact_tolerance + 2.0 * deviation);
        let mut pairs: BTreeMap<(usize, usize), [Vec<FaceName>; 2]> = BTreeMap::new();
        for contact in found {
            let [a, b] = contact.surfaces.map(|s| &surfaces[s]);
            let (low, high) = if a.body < b.body { (a, b) } else { (b, a) };
            let sides = pairs.entry((low.body, high.body)).or_default();
            for (side, surface) in [(0, low), (1, high)] {
                let face = &names[surface.face as usize];
                if !sides[side].contains(face) {
                    sides[side].push(face.clone());
                }
            }
        }
        Ok(pairs.into_values().collect())
    }

    /// Finds the study's contacts again and merges them into its rows
    /// (rows added by hand stay; an automatic row keeps its name and
    /// suppression). One undo step; none when nothing changes. Returns the
    /// rows.
    pub fn find_simulation_contacts(
        &mut self,
        name: &str,
    ) -> Result<Vec<StudyContact>, ModelError> {
        let mut study = self.simulation_study(name)?.clone();
        let found = self.detect_simulation_contacts(&study)?;
        study.contacts = merge_found(&study.contacts, found);
        let contacts = study.contacts.clone();
        self.edit_simulation_study(name, study)?;
        Ok(contacts)
    }

    /// Finds the contacts of a study being added or changed when it should:
    /// it has several bodies and automatic contacts, and it is new or its
    /// bodies or contact tolerance differ from `before`. A design whose
    /// faces cannot be triangulated keeps the rows it has.
    pub(super) fn refresh_simulation_contacts(
        &self,
        study: &mut SimulationStudy,
        before: Option<&SimulationStudy>,
    ) {
        // A study without a mesh joins nothing (mitcad#6074,
        // mitcad#6076, mitcad#6075).
        if !study.auto_contacts || study.bodies.len() < 2 || !study.kind.is_meshed() {
            return;
        }
        if let Some(before) = before
            && before.bodies == study.bodies
            && before.contact_tolerance == study.contact_tolerance
            && before.auto_contacts
            && before.kind.is_meshed()
        {
            return;
        }
        if let Ok(found) = self.detect_simulation_contacts(study) {
            study.contacts = merge_found(&study.contacts, found);
        }
    }
}
