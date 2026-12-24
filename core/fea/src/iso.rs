// SPDX-License-Identifier: MIT
//! Iso-surfaces of a nodal field through a tet10 mesh (mitcad#5178;
//! mitcad#1335 section 14, the results viewer): where a result quantity
//! takes a chosen value inside the bodies, drawn in the view.
//!
//! Each quadratic tetrahedron is cut into eight linear ones through its
//! mid-edge nodes (four at its corners and four around the inner
//! octahedron, split along the diagonal between the mid nodes of the edges
//! (0, 2) and (1, 3)), and the level set of each linear piece is a flat
//! triangle or quadrilateral found by marching tetrahedra (Doi and Koide,
//! "An efficient method of triangulating equi-valued surfaces by using
//! tetrahedral cells", IEICE Transactions E74, 1991): the field is linear
//! along each edge, so the surface crosses an edge whose ends lie on
//! either side of the value at the interpolated point. The pieces use the
//! nodes where the view draws them (deformed by the shown scale).

use mitcad_vec3::{self as v3, Vec3};

use crate::mesh::Mesh;

/// The eight linear tetrahedra of a tet10 by its local nodes (corners 0
/// to 3, then the mid nodes of the edges (0, 1), (1, 2), (0, 2), (0, 3),
/// (1, 3), (2, 3)).
const PIECES: [[usize; 4]; 8] = [
    [0, 4, 6, 7],
    [4, 1, 5, 8],
    [6, 5, 2, 9],
    [7, 8, 9, 3],
    [6, 8, 4, 5],
    [6, 8, 5, 9],
    [6, 8, 9, 7],
    [6, 8, 7, 4],
];

/// The triangles where `values` (one per node of `mesh`) equals `level`,
/// with the nodes at `places` (one per node: where they are drawn). A
/// piece with every node at the level, or a value that is not finite,
/// adds nothing.
pub fn iso_surface(mesh: &Mesh, values: &[f64], places: &[Vec3], level: f64) -> Vec<[Vec3; 3]> {
    let mut triangles = Vec::new();
    if values.len() != mesh.nodes.len() || places.len() != mesh.nodes.len() || !level.is_finite() {
        return triangles;
    }
    for element in &mesh.elements {
        for piece in PIECES {
            let nodes = piece.map(|local| element.nodes[local]);
            let v = nodes.map(|node| values[node]);
            if v.iter().any(|value| !value.is_finite()) {
                continue;
            }
            let p = nodes.map(|node| places[node]);
            cut_piece(&p, &v, level, &mut triangles);
        }
    }
    triangles
}

/// The level set of one linear tetrahedron: none when its nodes all lie on
/// one side, a triangle when one node is apart, two triangles when two are.
fn cut_piece(p: &[Vec3; 4], v: &[f64; 4], level: f64, out: &mut Vec<[Vec3; 3]>) {
    let above: Vec<usize> = (0..4).filter(|&i| v[i] >= level).collect();
    let below: Vec<usize> = (0..4).filter(|&i| v[i] < level).collect();
    let cross = |a: usize, b: usize| -> Vec3 {
        let span = v[b] - v[a];
        let t = if span == 0.0 {
            0.5
        } else {
            ((level - v[a]) / span).clamp(0.0, 1.0)
        };
        v3::add_scaled(p[a], v3::sub(p[b], p[a]), t)
    };
    match (above.len(), below.len()) {
        (1, 3) => {
            let a = above[0];
            out.push([cross(a, below[0]), cross(a, below[1]), cross(a, below[2])]);
        }
        (3, 1) => {
            let b = below[0];
            out.push([cross(b, above[0]), cross(b, above[1]), cross(b, above[2])]);
        }
        (2, 2) => {
            // The quadrilateral's corners in order round it: the edges
            // (a0, b0), (a0, b1), (a1, b1), (a1, b0).
            let (a0, a1) = (above[0], above[1]);
            let (b0, b1) = (below[0], below[1]);
            let q = [cross(a0, b0), cross(a0, b1), cross(a1, b1), cross(a1, b0)];
            out.push([q[0], q[1], q[2]]);
            out.push([q[0], q[2], q[3]]);
        }
        _ => {}
    }
}

/// The area of `triangles` (mm² for places in mm).
pub fn area(triangles: &[[Vec3; 3]]) -> f64 {
    triangles
        .iter()
        .map(|[a, b, c]| 0.5 * v3::norm(v3::cross(v3::sub(*b, *a), v3::sub(*c, *a))))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Tet10;

    /// One tet10 at the corners (0,0,0), (1,0,0), (0,1,0), (0,0,1), its
    /// mid nodes halfway.
    fn unit_tet() -> Mesh {
        let corners = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let mut nodes = corners.to_vec();
        for [a, b] in crate::mesh::TET10_EDGES {
            nodes.push(v3::scale(v3::add(corners[a], corners[b]), 0.5));
        }
        Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: std::array::from_fn(|i| i),
                body: 0,
            }],
            ..Mesh::default()
        }
    }

    #[test]
    fn a_linear_field_cuts_a_flat_triangle_of_the_right_size() {
        let mesh = unit_tet();
        // The field x: the level 0.5 cuts the triangle (0.5,0,0),
        // (0.5,0.5,0), (0.5,0,0.5), of area 1/8.
        let values: Vec<f64> = mesh.nodes.iter().map(|p| p[0]).collect();
        let triangles = iso_surface(&mesh, &values, &mesh.nodes, 0.5);
        assert!(!triangles.is_empty());
        for triangle in &triangles {
            for point in triangle {
                assert!((point[0] - 0.5).abs() < 1e-12, "{point:?}");
            }
        }
        assert!(
            (area(&triangles) - 0.125).abs() < 1e-12,
            "{}",
            area(&triangles)
        );
        // A level outside the values, or values of another mesh: nothing.
        assert!(iso_surface(&mesh, &values, &mesh.nodes, 2.0).is_empty());
        assert!(iso_surface(&mesh, &values[..4], &mesh.nodes, 0.5).is_empty());
    }

    #[test]
    fn the_pieces_fill_the_element() {
        // The eight linear pieces' volumes add up to the element's (1/6).
        let mesh = unit_tet();
        let volume: f64 = PIECES
            .iter()
            .map(|piece| {
                let p = piece.map(|local| mesh.nodes[local]);
                let d = |k: usize| v3::sub(p[k], p[0]);
                v3::dot(v3::cross(d(1), d(2)), d(3)).abs() / 6.0
            })
            .sum();
        assert!((volume - 1.0 / 6.0).abs() < 1e-12, "{volume}");
    }
}
