// SPDX-License-Identifier: MIT
//! The elements' quality for the mesh view (mitcad#1335 section 14,
//! mitcad#3352): each element's radius ratio and dihedral angles from its
//! corners, the worst elements, and the outside of the mesh coloured by
//! the quality of the element each boundary triangle belongs to, with the
//! element edges drawn over it (Show Mesh).
//!
//! The radius ratio is three times the inscribed sphere's radius over the
//! circumscribed one's: 1 for a regular tetrahedron, 0 for a flat one. The
//! dihedral angles are the interior angles between the faces at each of
//! the six edges (70.5° each for a regular tetrahedron); a sliver has one
//! near 0° or 180°.

use std::collections::HashSet;

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::StaticResult;
use crate::element::{NEARLY_FLAT, smallest_jacobian_ratio};
use crate::mesh::{Mesh, TET10_EDGES, TET10_FACES};
use crate::surface::{SurfaceField, outer_faces};

/// One element's quality.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElementQuality {
    /// The element's index in the mesh.
    pub element: usize,
    /// Its body (an index into the study's bodies).
    pub body: usize,
    /// Three times the inscribed sphere's radius over the circumscribed
    /// one's, 0 to 1.
    pub radius_ratio: f64,
    /// The smallest and largest interior dihedral angle, degrees.
    pub min_dihedral: f64,
    pub max_dihedral: f64,
    /// The mean of its corners.
    pub centre: Vec3,
}

/// The radius ratio of a tetrahedron by its corners (0 when it is flat).
pub fn radius_ratio([a, b, c, d]: [Vec3; 4]) -> f64 {
    let (ab, ac, ad) = (v3::sub(b, a), v3::sub(c, a), v3::sub(d, a));
    let six_volume = v3::dot(ab, v3::cross(ac, ad)).abs();
    let area = |p: Vec3, q: Vec3, r: Vec3| v3::norm(v3::cross(v3::sub(q, p), v3::sub(r, p))) / 2.0;
    let surface = area(a, b, c) + area(a, b, d) + area(a, c, d) + area(b, c, d);
    if six_volume <= 0.0 || surface <= 0.0 {
        return 0.0;
    }
    // r = 3 V / S.
    let inscribed = six_volume / 2.0 / surface;
    // The circumcentre's offset from a: (|ab|² (ac × ad) + |ac|² (ad × ab)
    // + |ad|² (ab × ac)) / (2 · 6V).
    let offset = v3::add(
        v3::add(
            v3::scale(v3::cross(ac, ad), v3::dot(ab, ab)),
            v3::scale(v3::cross(ad, ab), v3::dot(ac, ac)),
        ),
        v3::scale(v3::cross(ab, ac), v3::dot(ad, ad)),
    );
    let circumscribed = v3::norm(offset) / (2.0 * six_volume);
    if circumscribed <= 0.0 {
        return 0.0;
    }
    (3.0 * inscribed / circumscribed).clamp(0.0, 1.0)
}

/// The six interior dihedral angles of a tetrahedron (degrees), in the
/// order of [`TET10_EDGES`]; 0 for a flat one.
pub fn dihedral_angles(corners: [Vec3; 4]) -> [f64; 6] {
    // The face opposite corner i: its normal pointing away from corner i.
    let normal = |i: usize| -> Option<Vec3> {
        let others: Vec<usize> = (0..4).filter(|k| *k != i).collect();
        let (p, q, r) = (corners[others[0]], corners[others[1]], corners[others[2]]);
        let n = v3::unit(v3::cross(v3::sub(q, p), v3::sub(r, p)))?;
        Some(if v3::dot(n, v3::sub(corners[i], p)) > 0.0 {
            v3::scale(n, -1.0)
        } else {
            n
        })
    };
    let normals: Vec<Option<Vec3>> = (0..4).map(normal).collect();
    TET10_EDGES.map(|[a, b]| {
        // The edge (a, b) is shared by the faces opposite the other two
        // corners; the interior angle is 180° less the outer normals' one.
        let others: Vec<usize> = (0..4).filter(|k| *k != a && *k != b).collect();
        match (normals[others[0]], normals[others[1]]) {
            (Some(m), Some(n)) => 180.0 - v3::dot(m, n).clamp(-1.0, 1.0).acos().to_degrees(),
            _ => 0.0,
        }
    })
}

/// An element's quality from its corners.
pub fn element_quality(mesh: &Mesh, element: usize) -> ElementQuality {
    let tet = &mesh.elements[element];
    let corners = [0, 1, 2, 3].map(|k| mesh.nodes[tet.nodes[k]]);
    let angles = dihedral_angles(corners);
    let centre = v3::scale(
        corners.iter().fold([0.0; 3], |sum, p| v3::add(sum, *p)),
        0.25,
    );
    ElementQuality {
        element,
        body: tet.body,
        radius_ratio: radius_ratio(corners),
        min_dihedral: angles.iter().copied().fold(f64::INFINITY, f64::min),
        max_dihedral: angles.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        centre,
    }
}

/// The `count` elements of the lowest radius ratio, worst first (equal
/// ones by their index).
pub fn worst_elements(mesh: &Mesh, count: usize) -> Vec<ElementQuality> {
    let mut all: Vec<ElementQuality> = (0..mesh.elements.len())
        .map(|element| element_quality(mesh, element))
        .collect();
    all.sort_by(|a, b| {
        a.radius_ratio
            .total_cmp(&b.radius_ratio)
            .then(a.element.cmp(&b.element))
    });
    all.truncate(count);
    all
}

/// A node counts as near its body's largest stress from this share of it.
const NEAR_PEAK: f64 = 0.8;
/// The Jacobian ratio below which an element at the largest stress is said
/// to be nearly flat: a little below the one the mesher keeps
/// ([`NEARLY_FLAT`]), so that a mesh it straightened, moved to where its
/// body is, is not named for a rounding.
pub const FLAT_AT_PEAK: f64 = 0.9 * NEARLY_FLAT;

/// A nearly flat element where a body's stress is the largest or near it
/// (mitcad#6764).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatAtPeak {
    /// The body (an index into the study's bodies).
    pub body: usize,
    /// The element's most stressed node.
    pub node: usize,
    /// The element's smallest Jacobian over its straight-sided shape's.
    pub jacobian_ratio: f64,
}

/// The bodies whose largest von Mises stress in `result`, averaged at the
/// nodes, is read at or next to a nearly flat element, so that it may read
/// too high; of each body the element with the most stressed node.
pub fn flat_at_peak(mesh: &Mesh, result: &StaticResult) -> Vec<FlatAtPeak> {
    let stress: Vec<f64> = result
        .nodal_stress(mesh)
        .iter()
        .map(|tensor| tensor.von_mises())
        .collect();
    let count = mesh.elements.iter().map(|e| e.body + 1).max().unwrap_or(0);
    let mut peaks = vec![0.0_f64; count];
    for element in &mesh.elements {
        for node in element.nodes {
            peaks[element.body] = peaks[element.body].max(stress[node]);
        }
    }
    let mut found: Vec<Option<FlatAtPeak>> = vec![None; count];
    for (index, element) in mesh.elements.iter().enumerate() {
        let body = element.body;
        let node = element
            .nodes
            .into_iter()
            .fold(element.nodes[0], |most, node| {
                if stress[node] > stress[most] {
                    node
                } else {
                    most
                }
            });
        // Not near the peak, or no more stressed than the one found.
        let least = found[body].map_or(NEAR_PEAK * peaks[body], |f| stress[f.node]);
        if stress[node] <= 0.0
            || stress[node] < least
            || found[body].is_some_and(|f| stress[f.node] >= stress[node])
        {
            continue;
        }
        let jacobian_ratio = smallest_jacobian_ratio(&mesh.element_points(index), FLAT_AT_PEAK);
        if jacobian_ratio < FLAT_AT_PEAK {
            found[body] = Some(FlatAtPeak {
                body,
                node,
                jacobian_ratio,
            });
        }
    }
    found.into_iter().flatten().collect()
}

/// The outside of a mesh for Show Mesh: each boundary face of an element
/// as four flat triangles with its own six vertices, valued by the
/// element's radius ratio (so that an element's colour does not blend into
/// its neighbours'), and the element edges on the outside as segments
/// (corner to mid-edge node to corner), each once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QualitySurface {
    /// Points, values (radius ratios) and triangles; `min` and `max` the
    /// lowest and highest radius ratio on the outside.
    pub field: SurfaceField,
    /// Pairs of vertex indices into the field's points.
    pub edges: Vec<[u32; 2]>,
}

/// The outside of `mesh` valued by its elements' quality.
pub fn quality_surface(mesh: &Mesh) -> QualitySurface {
    let mut out = QualitySurface::default();
    let mut drawn: HashSet<(usize, usize)> = HashSet::new();
    let ratios: Vec<f64> = (0..mesh.elements.len())
        .map(|element| {
            let tet = &mesh.elements[element];
            radius_ratio([0, 1, 2, 3].map(|k| mesh.nodes[tet.nodes[k]]))
        })
        .collect();
    for (element, local) in outer_faces(mesh) {
        let nodes = TET10_FACES[local].map(|l| mesh.elements[element].nodes[l]);
        let first = out.field.points.len() as u32;
        for node in nodes {
            out.field.points.push(mesh.nodes[node]);
            out.field.values.push(ratios[element]);
        }
        // Corners 0, 1, 2 and the mid nodes of (0, 1), (1, 2), (2, 0).
        let v = [0, 1, 2, 3, 4, 5].map(|k| first + k);
        for triangle in [
            [v[0], v[3], v[5]],
            [v[3], v[1], v[4]],
            [v[5], v[4], v[2]],
            [v[3], v[4], v[5]],
        ] {
            out.field.triangles.push(triangle);
        }
        for (from, mid, to) in [(0, 3, 1), (1, 4, 2), (2, 5, 0)] {
            let key = (nodes[from].min(nodes[to]), nodes[from].max(nodes[to]));
            if drawn.insert(key) {
                out.edges.push([v[from], v[mid]]);
                out.edges.push([v[mid], v[to]]);
            }
        }
    }
    let values = &out.field.values;
    if values.is_empty() {
        out.field.min = 0.0;
        out.field.max = 0.0;
    } else {
        out.field.min = values.iter().copied().fold(f64::INFINITY, f64::min);
        out.field.max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Tet10;

    /// A mesh of one tet10 on these corners, the mid-edge nodes halfway.
    fn one(corners: [Vec3; 4]) -> Mesh {
        let mut nodes = corners.to_vec();
        for [a, b] in TET10_EDGES {
            nodes.push(v3::scale(v3::add(corners[a], corners[b]), 0.5));
        }
        Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                body: 0,
            }],
            ..Mesh::default()
        }
    }

    fn regular() -> [Vec3; 4] {
        [
            [1.0, 1.0, 1.0],
            [1.0, -1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0],
        ]
    }

    #[test]
    fn a_regular_tetrahedron_is_perfect() {
        let corners = regular();
        assert!((radius_ratio(corners) - 1.0).abs() < 1e-12);
        let expected = (1.0_f64 / 3.0).acos().to_degrees();
        for angle in dihedral_angles(corners) {
            assert!((angle - expected).abs() < 1e-9, "{angle}");
        }
    }

    #[test]
    fn a_corner_tetrahedron_has_right_angles() {
        let corners = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let angles = dihedral_angles(corners);
        // The edges at the corner meet at right angles: (0,1), (0,2), (0,3).
        for k in [0, 2, 3] {
            assert!((angles[k] - 90.0).abs() < 1e-9, "{angles:?}");
        }
        // The others between a coordinate plane and the slanted face.
        let slanted = (1.0_f64 / 3.0_f64.sqrt()).acos().to_degrees();
        for k in [1, 4, 5] {
            assert!((angles[k] - slanted).abs() < 1e-9, "{angles:?}");
        }
        let ratio = radius_ratio(corners);
        assert!(ratio > 0.5 && ratio < 1.0, "{ratio}");
    }

    #[test]
    fn a_sliver_is_found_worst() {
        let mut flat = regular();
        // Its last corner nearly in the plane of the others (x + y - z = 1),
        // over their triangle's middle.
        flat[3] = [0.3, 0.3, -0.3];
        let sliver = radius_ratio(flat);
        assert!(sliver < 0.2, "{sliver}");
        let flat_quality = element_quality(&one(flat), 0);
        assert!(flat_quality.min_dihedral < 10.0, "{flat_quality:?}");
        assert!(flat_quality.max_dihedral > 170.0, "{flat_quality:?}");

        let good = one(regular());
        let bad = one(flat);
        // Both in one mesh: the second element's nodes after the first's.
        let mut mesh = good.clone();
        let offset = mesh.nodes.len();
        mesh.nodes
            .extend(bad.nodes.iter().map(|p| v3::add(*p, [10.0, 0.0, 0.0])));
        mesh.elements.push(Tet10 {
            nodes: bad.elements[0].nodes.map(|n| n + offset),
            body: 1,
        });
        let worst = worst_elements(&mesh, 1);
        assert_eq!(worst.len(), 1);
        assert_eq!(worst[0].element, 1);
        assert_eq!(worst[0].body, 1);
        assert!((worst[0].centre[0] - 10.0).abs() < 1.0);
        assert_eq!(worst_elements(&mesh, 5).len(), 2);
    }

    #[test]
    fn the_outside_has_each_face_and_edge_once() {
        let surface = quality_surface(&one(regular()));
        // Four faces of six vertices each, four triangles each.
        assert_eq!(surface.field.points.len(), 24);
        assert_eq!(surface.field.triangles.len(), 16);
        // Six element edges, each as two segments.
        assert_eq!(surface.edges.len(), 12);
        assert!(surface.field.values.iter().all(|v| (v - 1.0).abs() < 1e-12));
        assert!((surface.field.min - 1.0).abs() < 1e-12);
        let count = surface.field.points.len() as u32;
        assert!(surface.edges.iter().flatten().all(|v| *v < count));
        assert!(surface.field.triangles.iter().flatten().all(|v| *v < count));
        assert_eq!(quality_surface(&Mesh::default()).field.max, 0.0);
    }
}
