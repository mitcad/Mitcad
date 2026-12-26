// SPDX-License-Identifier: MIT
//! The glyphs of a simulation study in the view (mitcad#1335 section 14,
//! mitcad#3881): each study body's surface triangulated where its
//! occurrence places it, with its faces' names and the points of the
//! vertices the study names, handed to
//! [`crate::simulation::glyphs::study_glyphs`].

use mitcad_vec3 as v3;

use super::{Document, ModelError};
use crate::kernel::Kernel;
use crate::simulation::glyphs::{Glyph, GlyphBody, study_glyphs};
use crate::simulation::{SimulationStudy, mesher};
use crate::topo::{FaceName, VertexName};

/// The triangulation's largest distance from the surface, as a share of
/// the body's box diagonal: fine enough to show where a glyph is.
const DEVIATION_SHARE: f64 = 1.0 / 500.0;

/// The triangulation's largest angle between neighbouring triangles.
const ANGLE: f64 = 0.35;

impl<K: Kernel> Document<K> {
    /// A study's glyphs (supports, loads, contacts' sides) on its bodies
    /// as the design has them now; a body that is gone or cannot be
    /// triangulated has none.
    pub fn simulation_glyphs(&self, name: &str) -> Result<Vec<Glyph>, ModelError> {
        Ok(self.simulation_glyphs_of(self.simulation_study(name)?))
    }

    /// The glyphs `study` would have in the design as it is now: one of the
    /// document's, or a copy of one with a support or a load as a panel has
    /// it before its OK (mitcad#6728).
    pub fn simulation_glyphs_of(&self, study: &SimulationStudy) -> Vec<Glyph> {
        // Supports and loads given in a coordinate system drawn in the
        // design's axes (mitcad#5178).
        let placed = self.simulation_study_in_design(study);
        let mut placed = placed.into_owned();
        // The thrust of the propeller studies its loads name (mitcad#6074).
        self.with_known_propeller_loads(&mut placed);
        // The faces its loads' areas lie on (mitcad#6151); the check tells
        // of an area off them.
        self.fill_area_faces(&mut placed);
        let study: &SimulationStudy = &placed;
        let vertices: Vec<&VertexName> = study
            .supports
            .iter()
            .map(|s| &s.at)
            .chain(study.loads.iter().map(|l| &l.at))
            .flat_map(|at| &at.vertices)
            .collect();
        let bodies: Vec<GlyphBody> = study
            .bodies
            .iter()
            .map(|body| match self.simulation_body_shape(body) {
                Some(Ok(shape)) => self.glyph_body(&shape, &vertices).unwrap_or_default(),
                _ => GlyphBody::default(),
            })
            .collect();
        let mut glyphs = study_glyphs(study, &bodies);
        // The beams' lines and the shells' outlines (mitcad#4809).
        if !study.idealisations.is_empty() {
            let sheets = self.simulation_sheet_mid_surfaces(study);
            for (index, body) in study.bodies.iter().enumerate() {
                let Some(kind) = crate::simulation::structural::idealisation_of(study, body.body)
                else {
                    continue;
                };
                let Some(Ok(shape)) = self.simulation_body_shape(body) else {
                    continue;
                };
                let mesh = study.mesh_for_body(body.body);
                let Ok(analysis) = mesher::analysis_body(self.kernel(), &shape, &mesh) else {
                    continue;
                };
                let name = self.simulation_body_label(study, body);
                let sheet = sheets.get(index).and_then(Option::as_ref);
                glyphs.extend(crate::simulation::glyphs::member_glyph(
                    &name, &analysis, kind, sheet,
                ));
            }
        }
        glyphs
    }

    /// A placed body's surface for the glyphs; None when the kernel cannot
    /// give it.
    pub(super) fn glyph_body(
        &self,
        shape: &K::Shape,
        vertices: &[&VertexName],
    ) -> Option<GlyphBody> {
        let kernel = self.kernel();
        let bounds = kernel.bounding_box(shape).ok()??;
        let diagonal = v3::distance(bounds.min, bounds.max);
        let deviation = (diagonal * DEVIATION_SHARE).max(1e-3);
        let triangulation = mesher::triangulation(kernel, shape, deviation, ANGLE).ok()?;
        let face_names: Vec<Vec<FaceName>> = kernel
            .faces(shape)
            .ok()?
            .into_iter()
            .map(|f| f.names.iter().filter_map(|n| n.parse().ok()).collect())
            .collect();
        let vertices = vertices
            .iter()
            .filter_map(|v| {
                kernel
                    .vertex_point(shape, v)
                    .ok()
                    .map(|p| (v.to_string(), p))
            })
            .collect();
        Some(GlyphBody {
            points: triangulation.points,
            triangles: triangulation.triangles,
            faces: triangulation.faces,
            face_names,
            vertices,
        })
    }
}
