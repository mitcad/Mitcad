// SPDX-License-Identifier: MIT
//! The glyphs of a simulation study in the view (mitcad#1335 section 14,
//! mitcad#3881): the surfaces of the study's bodies that a support, a load
//! or a contact names, triangulated where their occurrences place them, with
//! their faces' names and the points of the vertices the study names, handed
//! to [`crate::simulation::glyphs::study_glyphs`].
//!
//! A heavy body's triangulation takes seconds (mitcad#8221), so only the
//! bodies named are triangulated (of the others the box counts, for the
//! arrows' lengths and gravity's place), and what was worked out of a body is
//! kept while its shape and its place stay ([`GlyphSurfaces`]). The
//! application reads the glyphs in the background and lets the read give way
//! to the user's next action: a cancel fails it as cancelled at once while
//! the triangulation goes on over a copy of the body
//! ([`Kernel::continued_triangle_mesh_faces`]), and the next read takes it.
//! One that does not end is given up at the kernel's time limit, and the body
//! has no glyphs, as one that cannot be triangulated.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitcad_vec3::{self as v3, Vec3};

use super::{Document, ModelError};
use crate::abandon::{ContinuedKey, new_continued_reader};
use crate::exchange::MeshTolerance;
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::{Kernel, KernelError};
use crate::simulation::glyphs::{Glyph, GlyphBody, study_glyphs};
use crate::simulation::mesher::{self, AnalysisBody};
use crate::simulation::{MeshSettings, SimulationStudy, StudyBody};
use crate::topo::{EdgeName, FaceName, VertexName};
use crate::transform::Transform;

/// The triangulation's largest distance from the surface, as a share of
/// the body's box diagonal: fine enough to show where a glyph is.
const DEVIATION_SHARE: f64 = 1.0 / 500.0;

/// The triangulation's largest angle between neighbouring triangles.
const ANGLE: f64 = 0.35;

/// What the glyphs' reads worked out of one placed body, of the shape and the
/// place it had: each None until a read needs it.
struct Kept {
    version: u128,
    placement: Transform,
    /// The names of its faces.
    names: Option<Arc<Vec<Vec<FaceName>>>>,
    /// Its box in the design; none when the kernel cannot tell it.
    bounds: Option<Option<[Vec3; 2]>>,
    /// Its surface, without the points of vertices; none when it cannot be
    /// triangulated.
    surface: Option<Option<Arc<GlyphBody>>>,
    /// Its surface as the study's mesh sizes have it, of a body studied as a
    /// beam or a shell.
    analysis: Option<(MeshSettings, Option<Arc<AnalysisBody>>)>,
}

/// What the glyphs' reads worked out of the studies' bodies (mitcad#8221), by
/// body and occurrence path. A side cache of the document: it changes no
/// state.
pub(crate) struct GlyphSurfaces {
    kept: Mutex<HashMap<(BodyUid, Vec<OccurrenceUid>), Kept>>,
    /// The document's reader of the triangulations that go on past a cancel.
    reader: u64,
}

impl Default for GlyphSurfaces {
    fn default() -> Self {
        Self {
            kept: Mutex::default(),
            reader: new_continued_reader(),
        }
    }
}

impl GlyphSurfaces {
    fn kept(&self) -> MutexGuard<'_, HashMap<(BodyUid, Vec<OccurrenceUid>), Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a study's supports, loads and contacts name.
struct Named<'a> {
    faces: HashSet<String>,
    edges: Vec<&'a EdgeName>,
    vertices: Vec<&'a VertexName>,
    /// The bodies a contact names whole.
    bodies: Vec<BodyUid>,
}

impl<'a> Named<'a> {
    fn of(study: &'a SimulationStudy) -> Self {
        let places = || {
            let loads = study.loads.iter().map(|l| &l.at);
            study.supports.iter().map(|s| &s.at).chain(loads)
        };
        let contacts = || study.contacts.iter().filter(|c| !c.suppressed);
        Self {
            faces: places()
                .flat_map(|at| &at.faces)
                .chain(contacts().flat_map(|c| c.sides.iter().flatten()))
                .map(ToString::to_string)
                .collect(),
            edges: places().flat_map(|at| &at.edges).collect(),
            vertices: places().flat_map(|at| &at.vertices).collect(),
            bodies: contacts().filter_map(|c| c.itself).collect(),
        }
    }
}

impl<K: Kernel> Document<K> {
    /// A study's glyphs (supports, loads, contacts' sides) on its bodies
    /// as the design has them now; a body that is gone or cannot be
    /// triangulated has none.
    pub fn simulation_glyphs(&self, name: &str) -> Result<Vec<Glyph>, ModelError> {
        self.simulation_glyphs_of(self.simulation_study(name)?)
    }

    /// The glyphs `study` would have in the design as it is now: one of the
    /// document's, or a copy of one with a support or a load as a panel has
    /// it before its OK (mitcad#6728). An error only when the job that reads
    /// them is cancelled.
    pub fn simulation_glyphs_of(&self, study: &SimulationStudy) -> Result<Vec<Glyph>, ModelError> {
        // What was kept of bodies changed or gone goes.
        self.side_cache::<GlyphSurfaces>()
            .kept()
            .retain(|(body, _), kept| self.body_version(*body) == Some(kept.version));
        // Supports and loads given in a coordinate system drawn in the
        // design's axes (mitcad#5178).
        let placed = self.simulation_study_in_design(study);
        let mut placed = placed.into_owned();
        // The thrust of the propeller studies its loads name (mitcad#6074).
        self.with_known_propeller_loads(&mut placed);
        // The strips of the aircraft studies likewise (mitcad#8144).
        self.with_known_aircraft_loads(&mut placed);
        // The faces its loads' areas lie on (mitcad#6151); the check tells
        // of an area off them. Their bodies' surfaces are read first, so that
        // a cancel stops the read there too.
        self.area_surfaces(&placed, true)?;
        self.fill_area_faces(&mut placed);
        let study: &SimulationStudy = &placed;
        let named = Named::of(study);
        let mut bodies: Vec<Arc<GlyphBody>> = Vec::with_capacity(study.bodies.len());
        for body in &study.bodies {
            bodies.push(if self.glyph_names_body(body, &named)? {
                self.glyph_surface(body, true)?
                    .map(|surface| self.with_glyph_vertices(surface, body, &named.vertices))
                    .unwrap_or_default()
            } else if study.loads.is_empty() {
                Arc::default()
            } else {
                Arc::new(self.glyph_box(body)?)
            });
        }
        let mut glyphs = study_glyphs(study, &bodies);
        // The beams' lines and the shells' outlines (mitcad#4809).
        if !study.idealisations.is_empty() {
            let sheets = self.simulation_sheet_mid_surfaces(study);
            for (index, body) in study.bodies.iter().enumerate() {
                let Some(kind) = crate::simulation::structural::idealisation_of(study, body.body)
                else {
                    continue;
                };
                let mesh = study.mesh_for_body(body.body);
                let Some(analysis) = self.glyph_analysis(body, &mesh)? else {
                    continue;
                };
                let name = self.simulation_body_label(study, body);
                let sheet = sheets.get(index).and_then(Option::as_ref);
                glyphs.extend(crate::simulation::glyphs::member_glyph(
                    &name, &analysis, kind, sheet,
                ));
            }
        }
        Ok(glyphs)
    }

    /// The surfaces of the bodies that the loads' areas are looked for on, in
    /// the study's order: of all of them for an area that names no faces,
    /// else of those with a face named; none for the others, and nothing
    /// without an area.
    pub(super) fn area_surfaces(
        &self,
        study: &SimulationStudy,
        gives_way: bool,
    ) -> Result<Vec<Option<Arc<GlyphBody>>>, ModelError> {
        let on_areas: Vec<&[FaceName]> = study
            .loads
            .iter()
            .filter(|l| l.area.as_ref().is_some_and(|a| a.applied.is_some()))
            .map(|l| l.at.faces.as_slice())
            .collect();
        if on_areas.is_empty() {
            return Ok(Vec::new());
        }
        let anywhere = on_areas.iter().any(|faces| faces.is_empty());
        let mut surfaces = Vec::with_capacity(study.bodies.len());
        for body in &study.bodies {
            let named = anywhere
                || self
                    .glyph_names(body, gives_way)?
                    .iter()
                    .flatten()
                    .any(|name| on_areas.iter().any(|faces| faces.contains(name)));
            surfaces.push(if named {
                self.glyph_surface(body, gives_way)?
            } else {
                None
            });
        }
        Ok(surfaces)
    }

    /// What `slot` keeps of a placed body while its shape and its place stay
    /// and it is `current`, else made by `make`, which gets the key of a
    /// kernel call made for it; a make that fails keeps nothing.
    fn kept_of_glyphs<T: Clone>(
        &self,
        body: &StudyBody,
        slot: fn(&mut Kept) -> &mut Option<T>,
        current: impl Fn(&T) -> bool,
        make: impl FnOnce(ContinuedKey) -> Result<T, ModelError>,
    ) -> Result<T, ModelError> {
        let cache = self.side_cache::<GlyphSurfaces>();
        let version = self.body_version(body.body).unwrap_or_default();
        let placement = self.simulation_body_placement(body);
        let place = (body.body, self.simulation_body_path(body));
        if let Some(kept) = cache.kept().get_mut(&place)
            && kept.version == version
            && kept.placement == placement
            && let Some(found) = slot(kept).as_ref().filter(|found| current(found))
        {
            return Ok(found.clone());
        }
        let mut what = Fingerprint::new("glyph_surface");
        what.str(&body.body.to_string()).u128(version);
        for x in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
        {
            what.f64(*x);
        }
        let made = make(ContinuedKey {
            reader: cache.reader,
            what: what.finish(),
        })?;
        let mut all = cache.kept();
        let fresh = || Kept {
            version,
            placement,
            names: None,
            bounds: None,
            surface: None,
            analysis: None,
        };
        let kept = all.entry(place).or_insert_with(fresh);
        if kept.version != version || kept.placement != placement {
            *kept = fresh();
        }
        *slot(kept) = Some(made.clone());
        Ok(made)
    }

    /// Runs a kernel's `read` of a body: none when it fails. With `gives_way`
    /// a cancel of the job that reads the glyphs stops it, an error.
    fn glyph_read<R, E>(
        &self,
        gives_way: bool,
        read: impl FnOnce() -> Result<R, E>,
    ) -> Result<Option<R>, ModelError> {
        let Some(monitor) = self.monitor().filter(|_| gives_way) else {
            return Ok(read().ok());
        };
        if monitor.is_cancelled() {
            return Err(ModelError::Cancelled);
        }
        match self.kernel().interruptible(monitor, read) {
            Ok(made) => Ok(Some(made)),
            Err(_) if monitor.is_cancelled() => Err(ModelError::Cancelled),
            Err(_) => Ok(None),
        }
    }

    /// The names of a body's faces, in the kernel's order; none when it
    /// cannot list them.
    fn glyph_names(
        &self,
        body: &StudyBody,
        gives_way: bool,
    ) -> Result<Arc<Vec<Vec<FaceName>>>, ModelError> {
        self.kept_of_glyphs(
            body,
            |kept| &mut kept.names,
            |_| true,
            |_| {
                let Some(shape) = self.body_shape(body.body) else {
                    return Ok(Arc::default());
                };
                let faces = self.glyph_read(gives_way, || self.kernel().faces(shape))?;
                let names = faces
                    .unwrap_or_default()
                    .into_iter()
                    .map(|f| f.names.iter().filter_map(|n| n.parse().ok()).collect())
                    .collect();
                Ok(Arc::new(names))
            },
        )
    }

    /// Whether a support, a load or a contact names something on the body.
    fn glyph_names_body(&self, body: &StudyBody, named: &Named) -> Result<bool, ModelError> {
        if named.bodies.contains(&body.body) {
            return Ok(true);
        }
        if !named.faces.is_empty() || !named.edges.is_empty() {
            let names = self.glyph_names(body, true)?;
            let own: HashSet<String> = names.iter().flatten().map(ToString::to_string).collect();
            if !own.is_disjoint(&named.faces)
                || named
                    .edges
                    .iter()
                    .any(|edge| edge.faces().iter().all(|f| own.contains(&f.to_string())))
            {
                return Ok(true);
            }
        }
        Ok(self.body_shape(body.body).is_some_and(|shape| {
            named
                .vertices
                .iter()
                .any(|v| self.kernel().vertex_point(shape, v).is_ok())
        }))
    }

    /// A placed body's surface for the glyphs, without the points of
    /// vertices; none when the kernel cannot give it.
    fn glyph_surface(
        &self,
        body: &StudyBody,
        gives_way: bool,
    ) -> Result<Option<Arc<GlyphBody>>, ModelError> {
        let names = self.glyph_names(body, gives_way)?;
        self.kept_of_glyphs(
            body,
            |kept| &mut kept.surface,
            |_| true,
            |key| {
                let Some(Ok(shape)) = self.simulation_body_shape(body) else {
                    return Ok(None);
                };
                let shape: &K::Shape = &shape;
                let kernel = self.kernel();
                let bounds = self.glyph_read(gives_way, || kernel.bounding_box(shape))?;
                let Some(bounds) = bounds.flatten() else {
                    return Ok(None);
                };
                let diagonal = v3::distance(bounds.min, bounds.max);
                let tolerance = MeshTolerance {
                    deviation: (diagonal * DEVIATION_SHARE).max(1e-3),
                    angle: ANGLE,
                    face_triangles: 0,
                    max_edge: 0.0,
                };
                let whole = || kernel.triangle_mesh_faces(shape, &tolerance);
                let faced = self.glyph_read(gives_way, || {
                    if !gives_way || self.monitor().is_none() {
                        return whole();
                    }
                    match kernel.continued_triangle_mesh_faces(shape, &tolerance, key) {
                        Err(KernelError::Unsupported(_)) => whole(),
                        made => made,
                    }
                })?;
                Ok(faced.map(|faced| {
                    Arc::new(GlyphBody {
                        points: faced.mesh.vertices,
                        triangles: faced.mesh.triangles,
                        faces: faced.faces,
                        face_names: names.as_ref().clone(),
                        vertices: Vec::new(),
                    })
                }))
            },
        )
    }

    /// The surface with the points of those of `vertices` that the body has.
    fn with_glyph_vertices(
        &self,
        surface: Arc<GlyphBody>,
        body: &StudyBody,
        vertices: &[&VertexName],
    ) -> Arc<GlyphBody> {
        if vertices.is_empty() {
            return surface;
        }
        let Some(Ok(shape)) = self.simulation_body_shape(body) else {
            return surface;
        };
        let mut own = GlyphBody::clone(&surface);
        own.vertices = vertices
            .iter()
            .filter_map(|v| {
                let point = self.kernel().vertex_point(&shape, v).ok()?;
                Some((v.to_string(), point))
            })
            .collect();
        Arc::new(own)
    }

    /// A body that nothing names, for the arrows' lengths and gravity's
    /// place: the corners of its box, without triangles.
    fn glyph_box(&self, body: &StudyBody) -> Result<GlyphBody, ModelError> {
        let bounds = self.kept_of_glyphs(
            body,
            |kept| &mut kept.bounds,
            |_| true,
            |_| {
                let Some(Ok(shape)) = self.simulation_body_shape(body) else {
                    return Ok(None);
                };
                let bounds = self.glyph_read(true, || self.kernel().bounding_box(&shape))?;
                Ok(bounds.flatten().map(|b| [b.min, b.max]))
            },
        )?;
        Ok(GlyphBody {
            points: bounds.map(Vec::from).unwrap_or_default(),
            ..GlyphBody::default()
        })
    }

    /// The surface of a body studied as a beam or a shell with the mesh sizes
    /// `mesh`; none when it cannot be had.
    fn glyph_analysis(
        &self,
        body: &StudyBody,
        mesh: &MeshSettings,
    ) -> Result<Option<Arc<AnalysisBody>>, ModelError> {
        let (_, analysis) = self.kept_of_glyphs(
            body,
            |kept| &mut kept.analysis,
            |(sizes, _)| sizes == mesh,
            |_| {
                let analysis = match self.simulation_body_shape(body) {
                    Some(Ok(shape)) => self
                        .glyph_read(true, || mesher::analysis_body(self.kernel(), &shape, mesh))?,
                    _ => None,
                };
                Ok((mesh.clone(), analysis.map(Arc::new)))
            },
        )?;
        Ok(analysis)
    }
}
