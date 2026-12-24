// SPDX-License-Identifier: MIT
//! Straight-sided tet10 meshes of boxes, built as plain data (no mesher,
//! no kernel), and several of them joined as the bodies of one mesh.
//!
//! A box's face tags: 0 (x = low), 1 (x = high), 2 (y = low), 3 (y = high),
//! 4 (z = low), 5 (z = high); in a joined mesh body `b`'s faces are
//! `6 · b + tag`.

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::{BoundaryFace, Mesh, Tet10};

/// A box from `origin` to `origin + size` of `n` cells, six tetrahedra
/// each (the same Kuhn subdivision in every cell, so the mesh conforms).
pub fn block(origin: [f64; 3], size: [f64; 3], n: [usize; 3]) -> Mesh {
    let count = [2 * n[0] + 1, 2 * n[1] + 1, 2 * n[2] + 1];
    let index = |p: [usize; 3]| p[0] + count[0] * (p[1] + count[1] * p[2]);
    let mut nodes = vec![[0.0; 3]; count[0] * count[1] * count[2]];
    for k in 0..count[2] {
        for j in 0..count[1] {
            for i in 0..count[0] {
                let p = [i, j, k];
                nodes[index(p)] =
                    [0, 1, 2].map(|a| origin[a] + p[a] as f64 / (2 * n[a]) as f64 * size[a]);
            }
        }
    }
    let mut elements = Vec::new();
    let mut faces = Vec::new();
    for c in 0..n[2] {
        for b in 0..n[1] {
            for a in 0..n[0] {
                for order in [
                    [0, 1, 2],
                    [0, 2, 1],
                    [1, 0, 2],
                    [1, 2, 0],
                    [2, 0, 1],
                    [2, 1, 0],
                ] {
                    let mut corners = [[2 * a, 2 * b, 2 * c]; 4];
                    for step in 0..3 {
                        corners[step + 1] = corners[step];
                        corners[step + 1][order[step]] += 2;
                    }
                    let x = corners.map(|p| nodes[index(p)]);
                    if signed_volume(x) < 0.0 {
                        corners.swap(1, 2);
                    }
                    let mut element = [0; 10];
                    for (local, p) in corners.iter().enumerate() {
                        element[local] = index(*p);
                    }
                    for (edge, [p, q]) in TET10_EDGES.iter().enumerate() {
                        let m = [0, 1, 2].map(|k| (corners[*p][k] + corners[*q][k]) / 2);
                        element[4 + edge] = index(m);
                    }
                    let number = elements.len();
                    elements.push(Tet10 {
                        nodes: element,
                        body: 0,
                    });
                    for (local, face) in TET10_FACES.iter().enumerate() {
                        let on = [corners[face[0]], corners[face[1]], corners[face[2]]];
                        for axis in 0..3 {
                            for (side, value) in [(0, 0), (1, 2 * n[axis])] {
                                if on.iter().all(|p| p[axis] == value) {
                                    faces.push(BoundaryFace {
                                        element: number,
                                        local,
                                        face: (2 * axis + side) as u32,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Mesh {
        nodes,
        elements,
        faces,
        edges: Vec::new(),
        vertices: Vec::new(),
    }
}

/// The meshes as the bodies of one mesh, in their order; body `b`'s face
/// tags offset by `6 · b`.
pub fn join(parts: Vec<Mesh>) -> Mesh {
    let mut mesh = Mesh::default();
    for (body, part) in parts.into_iter().enumerate() {
        let offset = mesh.nodes.len();
        let first = mesh.elements.len();
        mesh.nodes.extend(part.nodes);
        mesh.elements
            .extend(part.elements.into_iter().map(|element| Tet10 {
                nodes: element.nodes.map(|node| node + offset),
                body,
            }));
        mesh.faces
            .extend(part.faces.into_iter().map(|face| BoundaryFace {
                element: face.element + first,
                local: face.local,
                face: face.face + 6 * body as u32,
            }));
    }
    mesh
}

/// The nodes lying on the plane `x = value` (within a micrometre's
/// millionth).
pub fn nodes_at_x(mesh: &Mesh, value: f64) -> Vec<usize> {
    (0..mesh.nodes.len())
        .filter(|&node| (mesh.nodes[node][0] - value).abs() < 1e-9)
        .collect()
}

fn signed_volume(x: [[f64; 3]; 4]) -> f64 {
    let d = |i: usize| [0, 1, 2].map(|k| x[i][k] - x[0][k]);
    let (a, b, c) = (d(1), d(2), d(3));
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}
