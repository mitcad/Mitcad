// SPDX-License-Identifier: MIT
//! The linear tetrahedra an impact analysis moves: every quadratic
//! tetrahedron of the study's mesh cut into eight through its ten nodes.
//!
//! The nodes are the mesh's own, so the results need no mesh beside the
//! study's: a displacement belongs to the same node in both. The four
//! corner pieces are halves of the tetrahedron; the octahedron between them
//! is cut along the diagonal that leaves its smallest piece largest. Which
//! diagonal is chosen shows on no face, so neighbours always fit.
//!
//! A curved element may be good as a quadratic one and still leave a flat or
//! inverted piece. Its edges are then made straight, which leaves every
//! piece an eighth of it; how many were is told with the results.

use mitcad_vec3::{self as v3, Vec3};

use crate::error::FeaError;
use crate::mesh::{Mesh, TET10_EDGES, TET10_FACES};
use crate::surface::outer_faces;

/// The pieces of one quadratic tetrahedron.
pub(super) const PIECES: usize = 8;

/// The pieces at its corners, by its local nodes: each its half.
const CORNERS: [[usize; 4]; 4] = [[0, 4, 6, 7], [4, 1, 5, 8], [6, 5, 2, 9], [7, 8, 9, 3]];

/// The octahedron's diagonals (two mid nodes of opposite edges) and the
/// other four mid nodes in order around each.
const DIAGONALS: [([usize; 2], [usize; 4]); 3] = [
    ([4, 9], [5, 6, 7, 8]),
    ([5, 7], [4, 6, 9, 8]),
    ([6, 8], [4, 5, 9, 7]),
];

/// A piece smaller than this share of an eighth of its straight element is
/// too flat to move by.
const LEAST_SHARE: f64 = 0.1;

/// The mesh as linear tetrahedra.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Linear {
    /// The nodes' places: the mesh's, some mid nodes moved onto their
    /// edges' middles.
    pub nodes: Vec<Vec3>,
    /// The tetrahedra, positively oriented; those of element `e` are
    /// `PIECES * e ..`.
    pub tets: Vec<[u32; 4]>,
    /// How many elements' edges were made straight.
    pub straightened: usize,
}

/// Six times a tetrahedron's volume, positive when positively oriented.
fn six_volumes(p: [Vec3; 4]) -> f64 {
    let a = v3::sub(p[1], p[0]);
    let b = v3::sub(p[2], p[0]);
    let c = v3::sub(p[3], p[0]);
    v3::dot(a, v3::cross(b, c))
}

/// The eight pieces of an element at `x` by its local nodes, and six times
/// the volume of the smallest.
fn pieces(x: &[Vec3; 10]) -> ([[usize; 4]; PIECES], f64) {
    let volume = |tet: &[usize; 4]| six_volumes(tet.map(|i| x[i]));
    let mut out = [[0; 4]; PIECES];
    out[..4].copy_from_slice(&CORNERS);
    let mut chosen = f64::NEG_INFINITY;
    for ([a, b], ring) in DIAGONALS {
        let mut cut = [[0; 4]; 4];
        for (k, tet) in cut.iter_mut().enumerate() {
            *tet = [a, b, ring[k], ring[(k + 1) % 4]];
        }
        // The ring runs the same way about the diagonal for all four.
        if cut.iter().map(volume).sum::<f64>() < 0.0 {
            for tet in &mut cut {
                tet.swap(2, 3);
            }
        }
        let least = cut.iter().map(volume).fold(f64::INFINITY, f64::min);
        if least > chosen {
            chosen = least;
            out[4..].copy_from_slice(&cut);
        }
    }
    let least = CORNERS.iter().map(volume).fold(chosen, f64::min);
    (out, least)
}

impl Linear {
    /// The linear tetrahedra of `mesh`.
    pub fn of(mesh: &Mesh) -> Result<Self, FeaError> {
        let mut nodes = mesh.nodes.clone();
        let mut straight = vec![false; mesh.elements.len()];
        // Straightening one element moves nodes its neighbours have, so the
        // look goes on until none asks for it; each is straightened once.
        loop {
            let mut changed = false;
            for (element, straight) in mesh.elements.iter().zip(&mut straight) {
                if *straight {
                    continue;
                }
                let x = element.nodes.map(|n| nodes[n]);
                let (_, least) = pieces(&x);
                let eighth = six_volumes([x[0], x[1], x[2], x[3]]) / PIECES as f64;
                if least > LEAST_SHARE * eighth {
                    continue;
                }
                for (mid, [a, b]) in TET10_EDGES.iter().enumerate() {
                    nodes[element.nodes[4 + mid]] = v3::combine(x[*a], 0.5, x[*b], 0.5);
                }
                *straight = true;
                changed = true;
            }
            if !changed {
                break;
            }
        }
        let mut tets = Vec::with_capacity(PIECES * mesh.elements.len());
        for element in &mesh.elements {
            let x = element.nodes.map(|n| nodes[n]);
            let (cut, least) = pieces(&x);
            if least <= 0.0 {
                return Err(FeaError::InvalidMesh(
                    "an element is inverted or flat; try another element size".to_owned(),
                ));
            }
            tets.extend(cut.map(|tet| tet.map(|i| element.nodes[i] as u32)));
        }
        Ok(Self {
            nodes,
            tets,
            straightened: straight.iter().filter(|s| **s).count(),
        })
    }

    /// Six times the volume of tetrahedron `index` with the nodes at `x`.
    pub fn six_volumes(&self, index: usize, x: &[Vec3]) -> f64 {
        six_volumes(self.tets[index].map(|n| x[n as usize]))
    }
}

/// A triangle of the mesh's outside, counter-clockwise seen from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Facet {
    /// Its nodes.
    pub nodes: [u32; 3],
    /// The linear tetrahedron it is a face of.
    pub tet: u32,
    /// The body it is on.
    pub body: u32,
}

/// The four triangles of a quadratic face, by its corners and mid nodes.
pub(super) fn quarters(face: [usize; 6]) -> [[usize; 3]; 4] {
    let [a, b, c, ab, bc, ca] = face;
    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
}

/// The outside of `mesh` in the linear tetrahedra's faces.
pub(super) fn facets(mesh: &Mesh, linear: &Linear) -> Vec<Facet> {
    let mut out = Vec::new();
    for (element, local) in outer_faces(mesh) {
        let body = mesh.elements[element].body as u32;
        let corners = TET10_FACES[local];
        let face = corners.map(|l| mesh.elements[element].nodes[l]);
        for (k, triangle) in quarters(face).into_iter().enumerate() {
            let nodes = triangle.map(|n| n as u32);
            // The first three are of the pieces at the face's corners, the
            // middle one of a piece of the octahedron.
            let piece = if k < 3 {
                corners[k]
            } else {
                (4..PIECES)
                    .find(|p| {
                        let tet = linear.tets[PIECES * element + p];
                        nodes.iter().all(|n| tet.contains(n))
                    })
                    .unwrap_or(4)
            };
            out.push(Facet {
                nodes,
                tet: (PIECES * element + piece) as u32,
                body,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Tet10;

    fn one(bend: f64) -> Mesh {
        let corners = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let mut nodes = corners.to_vec();
        for [a, b] in TET10_EDGES {
            nodes.push(v3::combine(corners[a], 0.5, corners[b], 0.5));
        }
        nodes[4][2] += bend;
        Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                body: 0,
            }],
            ..Mesh::default()
        }
    }

    #[test]
    fn a_straight_element_is_cut_into_eight_equal_pieces() {
        let mesh = one(0.0);
        let linear = Linear::of(&mesh).expect("a good element");
        assert_eq!(linear.tets.len(), PIECES);
        assert_eq!(linear.straightened, 0);
        for index in 0..PIECES {
            let six = linear.six_volumes(index, &linear.nodes);
            assert!((six - 1.0 / 8.0).abs() < 1e-14, "{index}: {six}");
        }
    }

    #[test]
    fn a_bent_edge_that_flattens_a_piece_is_made_straight() {
        let gently = Linear::of(&one(0.05)).expect("a good element");
        assert_eq!(gently.straightened, 0);
        assert_eq!(gently.nodes[4], [0.5, 0.0, 0.05]);
        let hard = Linear::of(&one(0.49)).expect("made straight");
        assert_eq!(hard.straightened, 1);
        assert_eq!(hard.nodes[4], [0.5, 0.0, 0.0]);
    }

    #[test]
    fn the_outside_is_closed_and_each_triangle_is_a_face_of_its_piece() {
        let mesh = one(0.0);
        let linear = Linear::of(&mesh).expect("a good element");
        let outside = facets(&mesh, &linear);
        assert_eq!(outside.len(), 16);
        let mut sum = [0.0; 3];
        for facet in &outside {
            let tet = linear.tets[facet.tet as usize];
            assert!(facet.nodes.iter().all(|n| tet.contains(n)));
            let p = facet.nodes.map(|n| linear.nodes[n as usize]);
            let area = v3::cross(v3::sub(p[1], p[0]), v3::sub(p[2], p[0]));
            // Outward: away from the element's middle.
            assert!(v3::dot(area, v3::sub(p[0], [0.2, 0.2, 0.2])) > 0.0);
            sum = v3::add(sum, area);
        }
        assert!(v3::norm(sum) < 1e-14);
    }
}
