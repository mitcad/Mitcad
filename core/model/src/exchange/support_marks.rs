// SPDX-License-Identifier: MIT
//! Support Regions in a slicer's 3MF project (mitcad#4406; the feature in
//! `features/support_regions.rs`, the marks in
//! `mesh_tools/support_marks.rs`, the slicers' format in
//! [`mitcad_3mf::paint`]).
//!
//! The export meshes a body as it does without marks (with each
//! triangle's face, as for faces coloured on their own, mitcad#2385) and
//! marks the triangles of that mesh by the body's Support Regions
//! features that are built and before the timeline marker, in timeline
//! order (a later region overrides an earlier one): their faces found by
//! their names on the body as exported, their profiles from their
//! sketches as built. Each marked triangle is written whole in its state,
//! as the slicer's painting of that dialect: the Bambu Studio family's
//! `paint_supports`, PrusaSlicer's `slic3rpe:custom_supports`. Cura has no
//! such painting, and a 3MF without a slicer's dialect, OBJ and STL get
//! nothing of it.

use crate::document::{BodyView, Document};
use crate::exchange::TriangleMesh;
use crate::features::cut_walls::{FaceFinder, OwnNames};
use crate::features::{FeatureDef, SupportRegionsDef};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::mesh_tools::support_marks::{MarkRegion, ProfileArea, ProfilePick, mark};
use crate::print_keys::Dialect;
use crate::topo::FaceName;

/// The export's warning when a support region's pick is no longer on its
/// body or in its sketch.
pub(crate) const GONE: &str = "some faces or sketch profiles of support regions are no longer on their \
                        bodies, so the slicer does not get their marks";

/// The painting a dialect's 3MF writes support marks as; None for one that
/// reads none (Cura).
pub(crate) fn support_attribute(dialect: Dialect) -> Option<&'static str> {
    match dialect {
        Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => {
            Some(mitcad_3mf::paint::BAMBU_SUPPORTS)
        }
        Dialect::PrusaSlicer => Some(mitcad_3mf::paint::PRUSA_SUPPORTS),
        Dialect::Cura => None,
    }
}

impl<K: Kernel> Document<K> {
    /// The Support Regions features that mark the body, built and before
    /// the timeline marker, in timeline order.
    pub(crate) fn support_regions_on(&self, body: BodyUid) -> Vec<&SupportRegionsDef> {
        self.features()
            .filter_map(|entry| {
                let FeatureDef::SupportRegions(def) = &entry.def else {
                    return None;
                };
                if def.body != body {
                    return None;
                }
                let output = self.feature_result(entry.uid)?.output.as_deref()?;
                output.result.is_ok().then_some(def)
            })
            .collect()
    }

    /// The painting of the body's triangles by `features`' regions as
    /// `attribute` ([`support_attribute`]): `mesh` the body's mesh as the
    /// export writes it, `faces` each triangle's face. None when no
    /// triangle is marked. What the export cannot mark any more (a face
    /// that is gone, a profile no longer in its sketch) is said in
    /// `warnings`, in words.
    pub(crate) fn support_paint(
        &self,
        body: &BodyView<'_, K::Shape>,
        features: &[&SupportRegionsDef],
        mesh: &TriangleMesh,
        faces: &[u32],
        attribute: &str,
        warnings: &mut Vec<String>,
    ) -> Option<mitcad_3mf::TrianglePaint> {
        let names: Vec<Vec<FaceName>> = self
            .kernel()
            .faces(body.shape)
            .unwrap_or_default()
            .into_iter()
            .map(|face| face.names.iter().filter_map(|n| n.parse().ok()).collect())
            .collect();
        let walls = OwnNames::of(self.cut_walls_on(body.uid));
        let finder = FaceFinder::new(&names, &walls);
        let mut regions = Vec::new();
        let mut gone = false;
        for def in features {
            for region in &def.regions {
                let mut picked: Vec<u32> = Vec::new();
                for name in &region.faces {
                    let found = finder.found(name);
                    gone |= found.is_empty();
                    picked.extend(found.into_iter().map(|(i, _)| i as u32));
                }
                picked.sort_unstable();
                picked.dedup();
                let mut profiles = Vec::new();
                for profile in &region.profiles {
                    let output = self.sketch_output(profile.sketch);
                    let Some((frame, found)) =
                        output.and_then(|o| o.found(&profile.region).map(|found| (o.frame, found)))
                    else {
                        gone = true;
                        continue;
                    };
                    profiles.push(ProfilePick {
                        frame,
                        areas: found
                            .regions
                            .iter()
                            .map(|r| ProfileArea {
                                outline: r.outline.clone(),
                                holes: r.holes.clone(),
                            })
                            .collect(),
                    });
                }
                // A region whose picks are all gone marks nothing (no
                // faces would read as no limit to its profiles).
                if (!region.faces.is_empty() && picked.is_empty())
                    || (!region.profiles.is_empty() && profiles.is_empty())
                {
                    continue;
                }
                regions.push(MarkRegion {
                    state: region.state,
                    faces: picked,
                    profiles,
                });
            }
        }
        if gone && !warnings.iter().any(|w| w == GONE) {
            warnings.push(GONE.to_owned());
        }
        let marks = mark(mesh, faces, &regions);
        if marks.states.iter().all(Option::is_none) {
            return None;
        }
        let values = marks
            .states
            .iter()
            .map(|state| {
                state
                    .and_then(|s| mitcad_3mf::paint::whole_triangle(s.code()))
                    .unwrap_or_default()
            })
            .collect();
        Some(mitcad_3mf::TrianglePaint {
            attribute: attribute.to_owned(),
            values,
        })
    }
}
