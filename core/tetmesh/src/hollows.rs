// SPDX-License-Identifier: MIT
//! Elements that fill the hollow of a concave face, taken out (mitcad#5949).
//!
//! Where an edge of the boundary cuts across a bore, an inner fillet or the
//! inside of a bend, its two triangles can belong to one element: its four
//! corners all lie on the face, so all of it lies in the hollow, outside the
//! body. It may be well shaped (a radius ratio of 0.57 across a quarter turn),
//! so nothing took it for wrong, and it kept the boundary off the face for
//! good: a new node in the middle of its edge ([`crate::chords`]) moves onto
//! the face only through the opposite edge, which lies on the face too, and
//! no element of its two halves is left with a volume. In the mesher's
//! comparison the farthest nodes of three bodies lay 0.2929 radii off a bore
//! or a fillet, `1 - cos 45°`, the middle of such an edge, before and after
//! those splits (0.930, 1.860 and 2.928 mm).
//!
//! Such an element is taken out: its two inner sides become the face's
//! triangles, the edge across the hollow is gone and the opposite one is the
//! boundary's. No element changes its shape. Free-form faces are looked at
//! on the body's reference triangulation.

use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use crate::curved::ON_SURFACE;
use crate::fieldcraft::project;
use crate::hash::{IdMap, IdSet};
use crate::reference::Reference;
use crate::volume::{BoundaryTriangle, VolumeMesh};

fn ordered(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn key3(mut t: [usize; 3]) -> [usize; 3] {
    t.sort_unstable();
    t
}

/// The corners of side `local` of `element`.
fn side(element: &[usize; 10], local: usize) -> [usize; 3] {
    [0, 1, 2].map(|k| element[TET10_FACES[local][k]])
}

/// An element in a hollow.
struct Hollow {
    element: usize,
    face: u32,
    /// The edge across the hollow, whose two triangles are the element's.
    across: (usize, usize),
    /// The opposite edge, which becomes the boundary's.
    opposite: (usize, usize),
}

/// An element's middle this much of its edge's length beyond the face is
/// outside the body: on an exact surface past the rounding, on a free-form
/// one past its triangulation's own facets.
const BEYOND: f64 = 1e-6;
const BEYOND_FACETS: f64 = 1e-3;

/// The elements with two sides on one curved face whose middle lies beyond
/// it, outside the body, and whose edge opposite the two sides' common one
/// is not on the boundary already.
fn hollows(
    mesh: &VolumeMesh,
    exact: &[Option<AnalyticSurface>],
    reference: Option<&Reference>,
) -> Vec<Hollow> {
    // The place next to a point on a curved face, and how far beyond it
    // counts.
    let onto = |f: u32, p: Vec3| -> Option<(Vec3, f64)> {
        match exact.get(f as usize).copied().flatten() {
            Some(AnalyticSurface::Plane { .. }) => None,
            Some(surface) => Some((project(&surface, p)?, BEYOND)),
            None => Some((reference?.on_face(f, p)?, BEYOND_FACETS)),
        }
    };
    let mut sides: IdMap<usize, Vec<usize>> = IdMap::default();
    let mut edges: IdSet<(usize, usize)> = IdSet::default();
    for (t, b) in mesh.boundary.iter().enumerate() {
        sides.entry(b.element).or_default().push(t);
        let c = side(&mesh.elements[b.element], b.local);
        edges.extend((0..3).map(|k| ordered(c[k], c[(k + 1) % 3])));
    }
    let mut out: Vec<Hollow> = sides
        .into_iter()
        .filter_map(|(element, list)| {
            let [s, t] = list[..] else { return None };
            let (s, t) = (mesh.boundary[s], mesh.boundary[t]);
            if s.face != t.face {
                return None;
            }
            let corners = &mesh.elements[element];
            // The corner opposite each of the two sides is the other's far
            // corner; the two left are the common edge.
            let (a, b) = (side(corners, s.local), side(corners, t.local));
            let far = |x: [usize; 3], y: [usize; 3]| x.into_iter().find(|n| !y.contains(n));
            let opposite = ordered(far(a, b)?, far(b, a)?);
            let mut common = a.into_iter().filter(|n| b.contains(n));
            let across = ordered(common.next()?, common.next()?);
            if edges.contains(&opposite) {
                return None;
            }
            // Out of the element through its two sides.
            let point = |n: usize| mesh.nodes[n];
            let middle = (0..4).fold([0.0; 3], |sum, k| {
                v3::add_scaled(sum, point(corners[k]), 0.25)
            });
            let outwards = [a, b].into_iter().fold([0.0; 3], |sum: Vec3, t| {
                let [p, q, r] = t.map(point);
                let normal = v3::cross(v3::sub(q, p), v3::sub(r, p));
                let turned = v3::dot(normal, v3::sub(p, middle)) < 0.0;
                v3::add_scaled(sum, normal, if turned { -1.0 } else { 1.0 })
            });
            let (place, least) = onto(s.face, middle)?;
            let to_face = v3::sub(place, middle);
            let length = v3::distance(point(across.0), point(across.1));
            let beyond = v3::dot(to_face, outwards) < 0.0 && v3::norm(to_face) > least * length;
            beyond.then_some(Hollow {
                element,
                face: s.face,
                across,
                opposite,
            })
        })
        .collect();
    out.sort_unstable_by_key(|h| h.element);
    out
}

/// Takes the elements out that lie in the hollow of a concave face; returns
/// how many. `exact` are the faces' analytic surfaces, `reference` has the
/// others; elements at a face neither has stay. `mesh.straightened` is kept
/// up for the exact ones (a free-form face's edges are counted at the
/// finish); the nodes no element uses any more stay until the improvement
/// drops them.
pub(crate) fn peel(
    mesh: &mut VolumeMesh,
    exact: &[Option<AnalyticSurface>],
    reference: Option<&Reference>,
) -> usize {
    let mut taken = 0;
    loop {
        // No two next to each other in one go: the second's sides are others
        // after the first.
        let mut touched: IdSet<usize> = IdSet::default();
        let list: Vec<Hollow> = hollows(mesh, exact, reference)
            .into_iter()
            .filter(|h| {
                let corners = &mesh.elements[h.element][..4];
                let free = corners.iter().all(|n| !touched.contains(n));
                if free {
                    touched.extend(corners.iter().copied());
                }
                free
            })
            .collect();
        if list.is_empty() {
            return taken;
        }
        taken += list.len();
        take_out(mesh, exact, &list);
    }
}

/// Whether the mid node `mid` of an edge on `surface` is off it.
fn off(mesh: &VolumeMesh, surface: &AnalyticSurface, (a, b): (usize, usize), mid: usize) -> bool {
    let p = mesh.nodes[mid];
    project(surface, p).is_some_and(|q| {
        v3::distance(p, q) > ON_SURFACE * v3::distance(mesh.nodes[a], mesh.nodes[b])
    })
}

/// The elements `list`, none next to another, out of the mesh.
fn take_out(mesh: &mut VolumeMesh, exact: &[Option<AnalyticSurface>], list: &[Hollow]) {
    let mut gone = vec![false; mesh.elements.len()];
    // The sides that become the boundary's, with their face.
    let mut bared: IdMap<[usize; 3], u32> = IdMap::default();
    for h in list {
        gone[h.element] = true;
        let element = mesh.elements[h.element];
        for end in [h.across.0, h.across.1] {
            bared.insert(key3([end, h.opposite.0, h.opposite.1]), h.face);
        }
        // The edges kept straight: the one across the hollow is gone, the
        // opposite one is on the face now, its mid node where it was.
        let Some(surface) = exact.get(h.face as usize).copied().flatten() else {
            continue;
        };
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let edge = ordered(element[*i], element[*j]);
            let mid = element[4 + k];
            if edge == h.across && off(mesh, &surface, edge, mid) {
                mesh.straightened = mesh.straightened.saturating_sub(1);
            } else if edge == h.opposite && off(mesh, &surface, edge, mid) {
                mesh.straightened += 1;
            }
        }
    }
    let mut index = vec![usize::MAX; mesh.elements.len()];
    let mut elements = Vec::with_capacity(mesh.elements.len() - list.len());
    let mut boundary = Vec::with_capacity(mesh.boundary.len());
    for (e, element) in mesh.elements.iter().enumerate() {
        if gone[e] {
            continue;
        }
        index[e] = elements.len();
        for local in 0..4 {
            if let Some(&face) = bared.get(&key3(side(element, local))) {
                boundary.push(BoundaryTriangle {
                    element: elements.len(),
                    local,
                    face,
                });
            }
        }
        elements.push(*element);
    }
    boundary.extend(
        mesh.boundary
            .iter()
            .filter(|b| !gone[b.element])
            .map(|b| BoundaryTriangle {
                element: index[b.element],
                ..*b
            }),
    );
    boundary.sort_unstable_by_key(|b| (b.element, b.local));
    mesh.elements = elements;
    mesh.boundary = boundary;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chords::split_long;
    use crate::chords::tests::{INNER, OUTER, on, tet10, volume};
    use crate::fieldcraft::analytic;
    use crate::surface::{FaceSurface, Triangulation};
    use crate::volume::MeshControl;
    use std::f64::consts::FRAC_PI_8;

    /// The comparison's bend (inside radius 6.35 mm, a wall of 1.905 mm)
    /// with one straight edge across its inside, from corner 0 to corner 1,
    /// and one element in the hollow: 2 and 3 on the bend half way round, 4
    /// on its outer side. The two elements in the wall are behind it.
    fn filled_bend() -> (VolumeMesh, Vec<FaceSurface>) {
        let corners = [
            on(INNER, 0.0, 0.0),
            on(INNER, 90.0, 0.0),
            on(INNER, 45.0, 4.0),
            on(INNER, 45.0, -4.0),
            on(OUTER, 45.0, 0.0),
        ];
        let mut mesh = tet10(
            &corners,
            &[[0, 1, 2, 3], [0, 2, 3, 4], [1, 2, 3, 4]],
            &|c| match (c.contains(&4), c.contains(&2) && c.contains(&3)) {
                (true, true) => None,
                (true, false) => Some(1),
                (false, false) => Some(0),
                (false, true) => None,
            },
        );
        // The edge across, and the two sides' other four edges.
        mesh.straightened = 5;
        let surfaces = vec![
            FaceSurface::Cylinder {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius: INNER,
            },
            FaceSurface::Other,
        ];
        (mesh, surfaces)
    }

    fn sides(mesh: &VolumeMesh, face: u32) -> Vec<[usize; 3]> {
        let mut out: Vec<[usize; 3]> = mesh
            .boundary
            .iter()
            .filter(|b| b.face == face)
            .map(|b| key3(side(&mesh.elements[b.element], b.local)))
            .collect();
        out.sort_unstable();
        out
    }

    /// The element in the hollow (22.27 mm³ of the mesh's 45.08) goes, the
    /// wall's two (11.40 mm³ each) stay as they were, their inner sides now
    /// the bend's, and no edge spans more than half the bend any more.
    #[test]
    fn an_element_in_the_hollow_of_a_bend_is_taken_out() {
        let (mut mesh, surfaces) = filled_bend();
        assert_eq!(sides(&mesh, 0), [[0, 1, 2], [0, 1, 3]]);
        assert!((volume(&mesh) - 45.0794).abs() < 1e-3, "{}", volume(&mesh));
        let exact: Vec<_> = surfaces.iter().map(analytic).collect();
        assert_eq!(peel(&mut mesh, &exact, None), 1);
        assert_eq!(mesh.elements.len(), 2);
        assert!((volume(&mesh) - 22.8099).abs() < 1e-3, "{}", volume(&mesh));
        assert_eq!(sides(&mesh, 0), [[0, 2, 3], [1, 2, 3]]);
        assert_eq!(
            sides(&mesh, 1),
            [[0, 2, 4], [0, 3, 4], [1, 2, 4], [1, 3, 4]]
        );
        // The edge from 2 to 3 lies along the bend, on it.
        assert_eq!(mesh.straightened, 4);
        assert_eq!(peel(&mut mesh, &exact, None), 0);
    }

    /// With it out there is nothing left to split; with a body on the inner
    /// side of the same cylinder (a shaft), the element is the body's own.
    #[test]
    fn the_bend_needs_no_split_and_a_shaft_keeps_its_elements() {
        let (mut mesh, surfaces) = filled_bend();
        let control = MeshControl::new();
        let splits = split_long(&mut mesh, &surfaces, None, FRAC_PI_8, 0.48, &control);
        assert_eq!(splits, Ok(0));
        assert_eq!((mesh.elements.len(), mesh.unsnapped), (2, 0));

        // The element alone, its sides at 2 and 3 on the shaft.
        let corners = [
            on(INNER, 0.0, 0.0),
            on(INNER, 90.0, 0.0),
            on(INNER, 45.0, 4.0),
            on(INNER, 45.0, -4.0),
        ];
        let mut shaft = tet10(&corners, &[[0, 1, 2, 3]], &|c| {
            (c.contains(&2) && c.contains(&3)).then_some(0)
        });
        let exact: Vec<_> = surfaces.iter().map(analytic).collect();
        assert_eq!(peel(&mut shaft, &exact, None), 0);
        assert_eq!(shaft.elements.len(), 1);
    }

    /// The same bend as a free-form face: the element goes by the body's
    /// reference triangulation (facets of 2.5°), and stays without it.
    #[test]
    fn the_hollow_of_a_free_form_face_is_found_on_its_reference() {
        let mut facets = Triangulation::default();
        for i in 0..=36u32 {
            for z in [-6.0, 6.0] {
                facets.points.push(on(INNER, 2.5 * f64::from(i), z));
            }
        }
        for i in 0..36u32 {
            let [a, b, c, d] = [2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3];
            facets.triangles.extend([[a, b, c], [b, d, c]]);
            facets.faces.extend([0, 0]);
        }
        let reference = Reference::new(&facets, |f| f == 0);
        let (mut mesh, _) = filled_bend();
        let exact = [None, None];
        assert_eq!(peel(&mut mesh, &exact, None), 0);
        assert_eq!(peel(&mut mesh, &exact, Some(&reference)), 1);
        assert_eq!(sides(&mesh, 0), [[0, 2, 3], [1, 2, 3]]);
        assert_eq!(mesh.straightened, 5);
    }
}
