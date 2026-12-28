// SPDX-License-Identifier: MIT
//! The checks after meshing (mitcad#1335, section 7.1), shown in the mesh
//! info: the mesh's volume against the body's, the largest distance of a
//! boundary node from its face's surface, the faces with no boundary
//! triangle, and the elements' quality (dihedral angles, radius ratio and
//! its distribution, scaled Jacobian, slivers).

use std::collections::BTreeSet;

use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use fieldcraft_mesh::tet::tet_quality_stats;
use mitcad_fea::element::smallest_jacobian_ratio;
use mitcad_fea::mesh::TET10_FACES;
use mitcad_vec3::{self as v3, Vec3};

use crate::fieldcraft::{analytic, project};
use crate::reference::Reference;
use crate::sizes::{LocalRegion, MeshSizes};
use crate::surface::SurfaceMesh;
use crate::volume::{MeshControl, MeshError, VolumeMesh};

/// The elements' quality, from their corners but for the curved ones'
/// Jacobian.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quality {
    /// Degrees.
    pub min_dihedral: f64,
    pub max_dihedral: f64,
    /// The inscribed sphere's radius over the circumscribed one's, times 3
    /// (1 for a regular tetrahedron).
    pub min_radius_ratio: f64,
    pub mean_radius_ratio: f64,
    pub min_scaled_jacobian: f64,
    /// The curved elements' smallest Jacobian over their straight-sided
    /// shape's (mitcad#6764, [`smallest_jacobian_ratio`]): 1 when every
    /// element is straight, near 0 when one is nearly folded flat.
    pub min_jacobian_ratio: f64,
    /// Elements with a dihedral angle below 10° or above 170°.
    pub slivers: usize,
    /// How many elements have a radius ratio in [0, 0.1), [0.1, 0.2), ...
    /// [0.9, 1].
    pub radius_ratios: [usize; 10],
}

/// What the checks found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshInfo {
    pub nodes: usize,
    pub elements: usize,
    /// The largest element size used (mm).
    pub size: f64,
    /// The mesh's volume (mm³).
    pub volume: f64,
    /// The body's own (mm³), when known.
    pub body_volume: Option<f64>,
    /// The largest distance of a boundary node from its face's surface
    /// (mm): from the exact surface where it is analytic, else from the
    /// reference triangulation (none: from the triangulation the mesh
    /// started from, 0).
    pub node_distance: f64,
    /// Faces of the body with no boundary triangle (lost: smaller than the
    /// elements).
    pub missing_faces: Vec<u32>,
    pub quality: Quality,
    /// Curved edges kept (partly) straight so that their elements stay
    /// valid.
    pub straightened: usize,
    /// Boundary nodes left off their face's exact surface, or off a
    /// free-form face's reference triangulation, for the same reason.
    pub unsnapped: usize,
    /// Rounded faces with fewer elements than the sizes ask for, the
    /// smallest element being too large for them ([`coarse_curves`]).
    pub coarse_curves: usize,
    /// Stages of the mesher that stopped early, in words.
    pub notes: Vec<String>,
    /// The worst elements and where they lie (mitcad#5949).
    pub weakest: Vec<crate::optimize::weakest::WeakElement>,
    /// The elements with a radius ratio under 0.3 by the places their
    /// corners lie at, the most first (mitcad#5949).
    pub poor: Vec<crate::optimize::weakest::PoorElements>,
    /// How long the body took to mesh, in seconds (mitcad#5178: the mesh
    /// info's meshing time); 0 until the caller that timed it sets it.
    pub seconds: f64,
}

impl MeshInfo {
    /// The mesh's volume against the body's: (mesh - body) / body.
    pub fn volume_difference(&self) -> Option<f64> {
        self.body_volume
            .filter(|v| *v > 0.0)
            .map(|body| (self.volume - body) / body)
    }
}

/// How many cylinders, spheres and tori are so small that the smallest
/// element is larger than the elements per 90° of the study would be there
/// (mitcad#sim-mend-mesh): they get fewer than it asks for. Not a face with
/// a local size as small as that. A mesh made finer than the study's sizes
/// ([`MeshSizes::finer`]) counts against the study's own.
pub fn coarse_curves(surface: &SurfaceMesh, sizes: &MeshSizes) -> usize {
    let diagonal = surface.triangulation.diagonal();
    let smallest = sizes.min_fraction(diagonal) * sizes.global(diagonal);
    let arc = sizes.arc() / sizes.refined;
    let of_its_own = |face: usize, size: f64| {
        sizes.local.iter().any(|local| {
            local.size <= size
                && matches!(&local.region, LocalRegion::Faces(faces)
                    if faces.iter().any(|f| *f as usize == face))
        })
    };
    surface
        .surfaces
        .iter()
        .enumerate()
        .filter(|(face, face_surface)| {
            let radius = match analytic(face_surface) {
                Some(
                    AnalyticSurface::Cylinder { radius, .. }
                    | AnalyticSurface::Sphere { radius, .. },
                ) => radius,
                Some(AnalyticSurface::Torus { minor, .. }) => minor,
                _ => return false,
            };
            let wanted = radius * arc;
            wanted < 0.99 * smallest && !of_its_own(*face, wanted)
        })
        .count()
}

/// The checks of a body's mesh.
pub fn check(
    mesh: &VolumeMesh,
    surface: &SurfaceMesh,
    reference: Option<&Reference>,
    straightened: usize,
    control: &MeshControl,
) -> Result<MeshInfo, MeshError> {
    let point = |n: usize| mesh.nodes[n];
    let mut volume = 0.0;
    for element in &mesh.elements {
        volume += mitcad_fea::element::volume(&element.map(point));
    }
    // Between its passes over the elements (mitcad#6426).
    control.check()?;
    let analytic: Vec<Option<AnalyticSurface>> = surface.surfaces.iter().map(analytic).collect();
    let mut node_distance: f64 = 0.0;
    let mut present = BTreeSet::new();
    for b in &mesh.boundary {
        present.insert(b.face);
        let element = &mesh.elements[b.element];
        for local in TET10_FACES[b.local] {
            let p = point(element[local]);
            let on: Option<Vec3> = match analytic.get(b.face as usize).copied().flatten() {
                Some(exact) => project(&exact, p),
                None => reference.and_then(|r| r.on_face(b.face, p)),
            };
            if let Some(q) = on {
                node_distance = node_distance.max(v3::distance(p, q));
            }
        }
    }
    control.check()?;
    let missing_faces = (0..surface.surfaces.len() as u32)
        .filter(|f| !present.contains(f))
        .collect();
    let corners: Vec<[u32; 4]> = mesh
        .elements
        .iter()
        .map(|e| [e[0], e[1], e[2], e[3]].map(|n| n as u32))
        .collect();
    let stats = tet_quality_stats(&mesh.nodes, &corners)
        .map_err(|_| MeshError::Failed("the elements' quality could not be measured".to_owned()))?;
    control.check()?;
    let mut radius_ratios = [0; 10];
    for element in &mesh.elements {
        let corners = [element[0], element[1], element[2], element[3]].map(point);
        let ratio = radius_ratio(corners);
        radius_ratios[((ratio * 10.0).floor().max(0.0) as usize).min(9)] += 1;
    }
    control.check()?;
    // Only an element that may be lower than the lowest before it is looked
    // at closely.
    let min_jacobian_ratio = (0..mesh.elements.len())
        .filter(|&e| crate::optimize::curved(mesh, e))
        .fold(1.0, |least: f64, e| {
            least.min(smallest_jacobian_ratio(&mesh.elements[e].map(point), least))
        });
    Ok(MeshInfo {
        nodes: mesh.nodes.len(),
        elements: mesh.elements.len(),
        size: mesh.size,
        volume,
        body_volume: surface.volume,
        node_distance,
        missing_faces,
        quality: Quality {
            min_dihedral: stats.min_dihedral,
            max_dihedral: stats.max_dihedral,
            min_radius_ratio: stats.min_radius_ratio,
            mean_radius_ratio: stats.mean_radius_ratio,
            min_scaled_jacobian: stats.min_scaled_jacobian,
            min_jacobian_ratio,
            slivers: stats.slivers,
            radius_ratios,
        },
        straightened: mesh.straightened + straightened,
        unsnapped: mesh.unsnapped,
        // Known by the sizes ([`crate::mesh_body_with`]).
        coarse_curves: 0,
        notes: mesh.notes.clone(),
        weakest: crate::optimize::weakest::weakest(
            mesh,
            &surface.surfaces,
            crate::optimize::weakest::NAMED,
        ),
        poor: crate::optimize::weakest::poor(
            mesh,
            &surface.surfaces,
            crate::optimize::weakest::NAMED_PLACES,
        ),
        seconds: 0.0,
    })
}

/// Three times the inscribed sphere's radius over the circumscribed one's.
fn radius_ratio([a, b, c, d]: [Vec3; 4]) -> f64 {
    let (ab, ac, ad) = (v3::sub(b, a), v3::sub(c, a), v3::sub(d, a));
    let six_volume = v3::dot(ab, v3::cross(ac, ad)).abs();
    let area = |p: Vec3, q: Vec3, r: Vec3| v3::norm(v3::cross(v3::sub(q, p), v3::sub(r, p))) / 2.0;
    let surface = area(a, b, c) + area(a, b, d) + area(a, c, d) + area(b, c, d);
    if six_volume <= 0.0 || surface <= 0.0 {
        return 0.0;
    }
    let inscribed = six_volume / 2.0 / surface;
    // The circumscribed sphere: |ab|² (ac × ad) + |ac|² (ad × ab) + |ad|² (ab × ac) over twice six times the volume.
    let numerator = v3::add(
        v3::add(
            v3::scale(v3::cross(ac, ad), v3::dot(ab, ab)),
            v3::scale(v3::cross(ad, ab), v3::dot(ac, ac)),
        ),
        v3::scale(v3::cross(ab, ac), v3::dot(ad, ad)),
    );
    let circumscribed = v3::norm(numerator) / (2.0 * six_volume);
    if circumscribed <= 0.0 {
        return 0.0;
    }
    (3.0 * inscribed / circumscribed).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sizes::LocalSize;
    use crate::surface::{FaceSurface, Triangulation};

    /// A body whose box has a diagonal of 100 mm: elements of 5 mm, none
    /// below a fiftieth of that, 0.1 mm. Four to 90° are π r / 8 long, so a
    /// radius below 0.8 / π = 0.2546 mm gets fewer.
    #[test]
    fn a_rounding_below_the_smallest_element_is_counted() {
        let axis = [0.0, 0.0, 1.0];
        let origin = [0.0; 3];
        let cylinder = |radius: f64| FaceSurface::Cylinder {
            origin,
            axis,
            radius,
        };
        let surface = SurfaceMesh {
            triangulation: Triangulation {
                points: vec![origin, [100.0, 0.0, 0.0]],
                triangles: Vec::new(),
                faces: Vec::new(),
            },
            surfaces: vec![
                FaceSurface::Plane {
                    point: origin,
                    normal: axis,
                },
                cylinder(0.27),
                cylinder(0.24),
                FaceSurface::Torus {
                    center: origin,
                    axis,
                    major: 10.0,
                    minor: 0.1,
                },
            ],
            reference: None,
            volume: None,
        };
        let sizes = MeshSizes::default();
        assert_eq!(coarse_curves(&surface, &sizes), 2);
        // A local size as small as its elements should be is enough.
        let local = MeshSizes {
            local: vec![LocalSize {
                region: LocalRegion::Faces(vec![2]),
                size: 0.05,
            }],
            ..MeshSizes::default()
        };
        assert_eq!(coarse_curves(&surface, &local), 1);
        // Refined, the elements are smaller and the study asks for no more:
        // with 0.07 mm the radius is 0.178 mm.
        assert_eq!(coarse_curves(&surface, &sizes.finer(0.7, 100.0)), 1);
    }
}
