// SPDX-License-Identifier: MIT
//! The analysis mesher of simulation studies (mitcad#1335 section 7.1,
//! mitcad#2630): a body's surface in, its quadratic tetrahedral mesh out.
//!
//! - [`surface`]: the one interface to the geometry, a closed, consistently
//!   oriented triangulation with each triangle's face, the faces' exact
//!   surfaces where they are analytic, a finer reference triangulation for
//!   the others and the body's volume. Today the model makes it from the
//!   OCCT body; the model's own kernel (mitcad#1767) will make the same.
//! - [`volume`]: the volume mesher behind one trait; [`fieldcraft`] is
//!   FieldCraft's (`third_party/fieldcraft`, vendored at a pinned commit).
//! - [`curved`]: mid-edge nodes of free-form faces onto the true surface,
//!   and those kept straight on curved analytic surfaces onto theirs,
//!   elements kept valid.
//! - [`entities`]: the body's edges and vertices in the mesh.
//! - [`checks`]: the checks after meshing, for the mesh info.
//!
//! No OCCT, no kernel, no model types: the model names the faces, edges and
//! vertices by the indices this crate returns.

// Element code indexes several arrays with one index.
#![allow(clippy::needless_range_loop)]

pub mod checks;
pub mod curved;
pub mod entities;
pub mod fieldcraft;
pub mod optimize;
pub mod reference;
pub mod sizes;
pub mod surface;
pub mod volume;
// The mesher's diagnosis (mitcad#5585).
pub mod diagnosis;
// The surface sized to the field before the volume (mitcad#5585).
pub mod surface_sizing;
// Edges across too much of a curved face split at it (mitcad#5951).
mod chords;
// Hash maps keyed by a mesh's numbers (mitcad#5585).
mod hash;
// A wall's thickness within a reach (mitcad#5951, mitcad#5585).
mod walls;
// The time of each part of the meshing, and the elements in the hollows of
// concave faces taken out (mitcad#5949).
mod hollows;
mod stages;
// The place on the body's faces next to a point, the free-form ones'
// included (mitcad#5949).
mod onto;
// The sheet of its cone or torus each face lies on (mitcad#5949).
mod sheets;
// The element size at a place, exact near small faces, and FieldCraft's
// quality mesher on it (mitcad#sim-mend-mesh).
mod field;
mod quality;
// FieldCraft's smoothing, flips and improvement on several cores, the mesh
// the same (mitcad#7201).
mod improving;
mod removals;
mod smoothing;
// The certified element test without its general polynomials, boxes found by
// place, and the quadratic elements made on several cores (mitcad#7201).
mod boxes;
mod certified;
mod quadratic;

pub use checks::{MeshInfo, Quality};
pub use entities::{Corner, EdgeChain};
pub use fieldcraft::FieldCraftMesher;
pub use sizes::{LocalRegion, LocalSize, MeshSizes, SurfaceTolerance};
pub use surface::{FaceSurface, SurfaceMesh, Triangulation};
pub use volume::{BoundaryTriangle, MeshControl, MeshError, MeshStep, VolumeMesh, VolumeMesher};

use reference::Reference;

/// A body's mesh with what tells its faces, edges and vertices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyTetMesh {
    /// The mesh of the body alone (every element's body 0); each boundary
    /// triangle's tag is its face's index. Edges and vertices are not
    /// tagged here: [`Self::chains`] and [`Self::corners`] are, by faces.
    pub mesh: mitcad_fea::Mesh,
    pub chains: Vec<EdgeChain>,
    pub corners: Vec<Corner>,
    pub info: MeshInfo,
}

/// Meshes a body with FieldCraft's mesher.
pub fn mesh_body(
    surface: &SurfaceMesh,
    sizes: &MeshSizes,
    control: &MeshControl,
) -> Result<BodyTetMesh, MeshError> {
    mesh_body_with(&FieldCraftMesher, surface, sizes, control)
}

/// Meshes a body: its surface checked ([`SurfaceMesh::check`], refused in
/// words), the volume meshed, the mid-edge nodes of free-form faces put on
/// the reference triangulation, the nodes no element uses dropped, the
/// edges and vertices found and the checks run.
pub fn mesh_body_with(
    mesher: &dyn VolumeMesher,
    surface: &SurfaceMesh,
    sizes: &MeshSizes,
    control: &MeshControl,
) -> Result<BodyTetMesh, MeshError> {
    surface.check().map_err(MeshError::Surface)?;
    let volume = mesher.mesh(surface, sizes, control)?;
    let mut meshed = finish(volume, surface, control)?;
    meshed.info.coarse_curves = checks::coarse_curves(surface, sizes);
    Ok(meshed)
}

/// A volume mesh made a body's mesh: the mid-edge nodes of free-form faces
/// put on the reference triangulation and those kept straight on curved
/// analytic surfaces onto theirs ([`curved::place`]), the nodes no element
/// uses dropped,
/// the edges and vertices found and the checks run.
pub(crate) fn finish(
    mut volume: VolumeMesh,
    surface: &SurfaceMesh,
    control: &MeshControl,
) -> Result<BodyTetMesh, MeshError> {
    control.check()?;
    let free_form = |f: u32| {
        surface
            .surfaces
            .get(f as usize)
            .is_some_and(|s| !s.is_analytic())
    };
    let reference = surface
        .reference
        .as_ref()
        .filter(|_| surface.surfaces.iter().any(|s| !s.is_analytic()))
        .map(|r| Reference::new(r, free_form));
    // The edges on free-form faces short of their place, and the ones the
    // volume mesher kept straight on analytic surfaces that now reach
    // theirs (mitcad#5951).
    let (straightened, reached) =
        curved::place(&mut volume, &surface.surfaces, reference.as_ref(), control)?;
    volume.straightened = volume.straightened.saturating_sub(reached);
    control.check()?;
    compact(&mut volume);
    let (chains, corners) = entities::find(&volume);
    control.check()?;
    let info = checks::check(&volume, surface, reference.as_ref(), straightened, control)?;
    control.check()?;
    stages::mark("edges-curved-and-checks");
    let mesh = mitcad_fea::Mesh {
        nodes: volume.nodes,
        elements: volume
            .elements
            .iter()
            .map(|&nodes| mitcad_fea::Tet10 { nodes, body: 0 })
            .collect(),
        faces: volume
            .boundary
            .iter()
            .map(|b| mitcad_fea::BoundaryFace {
                element: b.element,
                local: b.local,
                face: b.face,
            })
            .collect(),
        edges: Vec::new(),
        vertices: Vec::new(),
    };
    Ok(BodyTetMesh {
        mesh,
        chains,
        corners,
        info,
    })
}

/// Drops the nodes no element uses (points of the triangulation the mesher
/// removed) and numbers the rest in order.
fn compact(mesh: &mut VolumeMesh) {
    const NONE: usize = usize::MAX;
    let mut number = vec![NONE; mesh.nodes.len()];
    let mut nodes = Vec::with_capacity(mesh.nodes.len());
    for element in &mut mesh.elements {
        for node in element.iter_mut() {
            if number[*node] == NONE {
                number[*node] = nodes.len();
                nodes.push(mesh.nodes[*node]);
            }
            *node = number[*node];
        }
    }
    mesh.nodes = nodes;
}
