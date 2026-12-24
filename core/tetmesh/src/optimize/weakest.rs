// SPDX-License-Identifier: MIT
//! A finished mesh's worst elements and where they lie (mitcad#5949): what
//! their corners and edges are on says which operation of [`super`] could
//! still reach them. The diagnosis's worst elements
//! ([`crate::diagnosis::WorstElement`]) are those before the improvement.
//! [`poor`] counts all elements under a radius ratio of 0.3 the same way:
//! where a body has more of them than the reference, by the places they lie
//! at and how many are needles at a short edge, which only a collapse of
//! that edge would mend.

use std::collections::BTreeMap;

use fieldcraft_mesh::tet::measure;
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use super::{SNAPPED, SPLIT_BELOW, Shape, corners, corners4, forms};
use crate::hash::IdMap;
use crate::onto::Onto;
use crate::surface::FaceSurface;
use crate::volume::VolumeMesh;

/// The worst elements a mesh's checks name, and the places of its poor
/// ones.
pub const NAMED: usize = 3;
pub const NAMED_PLACES: usize = 5;

/// An element is a needle when its shortest edge is less than this of its
/// longest.
const NEEDLE: f64 = 0.2;

/// One of a finished mesh's worst elements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeakElement {
    pub radius_ratio: f64,
    /// Its smallest and largest dihedral angle, degrees.
    pub min_dihedral: f64,
    pub max_dihedral: f64,
    /// Its shortest and longest edge, mm.
    pub shortest_edge: f64,
    pub longest_edge: f64,
    /// What each corner lies on: "inside" the body, one face by its
    /// surface's kind ("plane", "cylinder", ... or "free-form"), the
    /// "edge" between two faces, or a "corner" of three or more, which
    /// never moves.
    pub corners: Vec<&'static str>,
    /// Where each corner is, and how far it lies off the exact surface or
    /// curve it belongs on, mm: 0 when it is there, inside the body, at a
    /// corner of it and on a free-form face.
    pub at: Vec<Vec3>,
    pub off: Vec<f64>,
    /// Its edges inside the body, inside one face and between two faces.
    pub edges_inside: usize,
    pub edges_on_face: usize,
    pub edges_between_faces: usize,
    /// Its edges kept straighter than their analytic faces for their
    /// elements' validity.
    pub edges_kept_straight: usize,
}

fn kind(surface: Option<&FaceSurface>) -> &'static str {
    match surface {
        Some(FaceSurface::Plane { .. }) => "plane",
        Some(FaceSurface::Cylinder { .. }) => "cylinder",
        Some(FaceSurface::Cone { .. }) => "cone",
        Some(FaceSurface::Sphere { .. }) => "sphere",
        Some(FaceSurface::Torus { .. }) => "torus",
        Some(FaceSurface::Other) | None => "free-form",
    }
}

/// The poor elements (radius ratio under 0.3) whose corners lie at the same
/// kinds of place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoorElements {
    /// As [`WeakElement::corners`], in alphabetical order.
    pub corners: Vec<&'static str>,
    pub elements: usize,
    /// Those whose shortest edge is under a fifth of the longest.
    pub needles: usize,
}

/// The faces at each boundary corner node.
fn faces_at(mesh: &VolumeMesh) -> IdMap<usize, Vec<u32>> {
    let mut faces: IdMap<usize, Vec<u32>> = IdMap::default();
    for b in &mesh.boundary {
        for &local in &TET10_FACES[b.local][..3] {
            let on = faces.entry(mesh.elements[b.element][local]).or_default();
            if !on.contains(&b.face) {
                on.push(b.face);
            }
        }
    }
    faces
}

/// What each corner of `element` lies on ([`WeakElement::corners`]).
fn places(
    element: &[usize; 10],
    faces: &IdMap<usize, Vec<u32>>,
    surfaces: &[FaceSurface],
) -> Vec<&'static str> {
    corners4(element)
        .iter()
        .map(|n| match faces.get(n).map(Vec::as_slice) {
            None | Some([]) => "inside",
            Some([f]) => kind(surfaces.get(*f as usize)),
            Some([_, _]) => "edge",
            Some(_) => "corner",
        })
        .collect()
}

/// The shortest and longest edge of element `e`.
fn edge_range(mesh: &VolumeMesh, e: usize) -> (f64, f64) {
    let x = corners(mesh, e);
    TET10_EDGES
        .iter()
        .map(|&[i, j]| v3::distance(x[i], x[j]))
        .fold((f64::INFINITY, 0.0_f64), |(lo, hi), d| {
            (lo.min(d), hi.max(d))
        })
}

/// The poor elements of `mesh` by the kinds of place their corners lie at,
/// the most first; at most `count` such places.
pub fn poor(mesh: &VolumeMesh, surfaces: &[FaceSurface], count: usize) -> Vec<PoorElements> {
    let faces = faces_at(mesh);
    let mut groups: BTreeMap<Vec<&'static str>, (usize, usize)> = BTreeMap::new();
    for (e, shape) in forms(mesh).into_iter().enumerate() {
        if shape.ratio >= SPLIT_BELOW {
            continue;
        }
        let mut corners = places(&mesh.elements[e], &faces, surfaces);
        corners.sort_unstable();
        let (shortest, longest) = edge_range(mesh, e);
        let group = groups.entry(corners).or_default();
        group.0 += 1;
        group.1 += usize::from(shortest < NEEDLE * longest);
    }
    let mut out: Vec<PoorElements> = groups
        .into_iter()
        .map(|(corners, (elements, needles))| PoorElements {
            corners,
            elements,
            needles,
        })
        .collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.elements));
    out.truncate(count);
    out
}

/// The `count` elements of `mesh` with the lowest radius ratio, the worst
/// first, then the one with the dihedral angle nearest 0° or 180° when it is
/// not among them.
pub fn weakest(mesh: &VolumeMesh, surfaces: &[FaceSurface], count: usize) -> Vec<WeakElement> {
    let shapes = forms(mesh);
    let mut ranked: Vec<(f64, usize)> = shapes
        .iter()
        .enumerate()
        .map(|(e, shape)| (shape.ratio, e))
        .collect();
    ranked.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    ranked.truncate(count);
    if ranked.is_empty() {
        return Vec::new();
    }
    if let Some((e, shape)) = shapes
        .iter()
        .enumerate()
        .min_by(|x, y| x.1.sine().total_cmp(&y.1.sine()))
        && ranked.iter().all(|r| r.1 != e)
    {
        ranked.push((shape.ratio, e));
    }
    let shape = Shape::new(mesh, surfaces, None);
    let faces = faces_at(mesh);
    let onto = Onto::new(surfaces, None);
    let off = |n: usize| {
        let p = mesh.nodes[n];
        faces
            .get(&n)
            .and_then(|on| onto.node(on, p, mesh.size))
            .map_or(0.0, |q| v3::distance(p, q))
    };
    let analytic = |f: u32| shape.surfaces.get(f as usize).is_some_and(Option::is_some);
    ranked
        .into_iter()
        .map(|(radius_ratio, e)| {
            let element = &mesh.elements[e];
            let (min_dihedral, max_dihedral) = measure::dihedral_range(&corners(mesh, e));
            let (shortest_edge, longest_edge) = edge_range(mesh, e);
            let mut weak = WeakElement {
                radius_ratio,
                min_dihedral,
                max_dihedral,
                shortest_edge,
                longest_edge,
                corners: places(element, &faces, surfaces),
                at: corners(mesh, e).to_vec(),
                off: corners4(element).map(off).to_vec(),
                ..WeakElement::default()
            };
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (element[*i], element[*j]);
                let Some(&(f, g)) = shape.edge_face.get(&(a.min(b), a.max(b))) else {
                    weak.edges_inside += 1;
                    continue;
                };
                if f == g {
                    weak.edges_on_face += 1;
                } else {
                    weak.edges_between_faces += 1;
                }
                let (pa, pb, at) = (mesh.nodes[a], mesh.nodes[b], mesh.nodes[element[4 + k]]);
                if analytic(f)
                    && analytic(g)
                    && shape.mid(a, b, pa, pb).is_none_or(|q| {
                        v3::distance(at, q) > SNAPPED * v3::distance(pa, pb).max(1e-300)
                    })
                {
                    weak.edges_kept_straight += 1;
                }
            }
            weak
        })
        .collect()
}
