// SPDX-License-Identifier: MIT
//! Structured tet10 meshes as plain data for the thermal tests: a box of
//! `n` cells in parameter space (u, v, w) ∈ [0, 1]³, six tetrahedra per
//! cell (the same Kuhn subdivision in every cell, so the mesh is
//! conforming), mapped to space by a function; the mid-edge nodes on the
//! mapped curve.
//!
//! Face tags: 0 (u = 0), 1 (u = 1), 2 (v = 0), 3 (v = 1), 4 (w = 0),
//! 5 (w = 1).

#![allow(dead_code)]

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::{BoundaryFace, Mesh, Tet10};

/// A mapped structured mesh of one body.
pub fn mapped(n: [usize; 3], map: impl Fn([f64; 3]) -> [f64; 3]) -> Mesh {
    let size = [2 * n[0] + 1, 2 * n[1] + 1, 2 * n[2] + 1];
    let index = |p: [usize; 3]| p[0] + size[0] * (p[1] + size[1] * p[2]);
    let mut nodes = vec![[0.0; 3]; size[0] * size[1] * size[2]];
    for k in 0..size[2] {
        for j in 0..size[1] {
            for i in 0..size[0] {
                nodes[index([i, j, k])] = map([
                    i as f64 / (2 * n[0]) as f64,
                    j as f64 / (2 * n[1]) as f64,
                    k as f64 / (2 * n[2]) as f64,
                ]);
            }
        }
    }
    let permutations = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let mut elements = Vec::new();
    let mut faces = Vec::new();
    for c in 0..n[2] {
        for b in 0..n[1] {
            for a in 0..n[0] {
                for order in permutations {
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
                        element[4 + edge] = index([
                            (corners[*p][0] + corners[*q][0]) / 2,
                            (corners[*p][1] + corners[*q][1]) / 2,
                            (corners[*p][2] + corners[*q][2]) / 2,
                        ]);
                    }
                    let number = elements.len();
                    elements.push(Tet10 {
                        nodes: element,
                        body: 0,
                    });
                    for (local, face) in TET10_FACES.iter().enumerate() {
                        let face_corners = [corners[face[0]], corners[face[1]], corners[face[2]]];
                        for axis in 0..3 {
                            for (side, value) in [(0, 0), (1, 2 * n[axis])] {
                                if face_corners.iter().all(|p| p[axis] == value) {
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
        ..Mesh::default()
    }
}

/// A box from the origin to `size`.
pub fn block(size: [f64; 3], n: [usize; 3]) -> Mesh {
    mapped(n, |p| [p[0] * size[0], p[1] * size[1], p[2] * size[2]])
}

/// A box from `origin` to `origin + size`.
pub fn block_at(origin: [f64; 3], size: [f64; 3], n: [usize; 3]) -> Mesh {
    mapped(n, |p| [0, 1, 2].map(|k| origin[k] + p[k] * size[k]))
}

/// The meshes as the bodies of one mesh (each its own nodes), in their
/// order; body `b`'s face tags offset by `6 · b`.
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

/// A part of a thick tube about Z: radii `inner` to `outer` (u), angles 0
/// to `sweep` (v), height 0 to `height` (w).
pub fn tube(inner: f64, outer: f64, sweep: f64, height: f64, n: [usize; 3]) -> Mesh {
    mapped(n, |p| {
        let r = inner + p[0] * (outer - inner);
        let angle = p[1] * sweep;
        [r * angle.cos(), r * angle.sin(), p[2] * height]
    })
}

fn signed_volume(x: [[f64; 3]; 4]) -> f64 {
    let a = [x[1][0] - x[0][0], x[1][1] - x[0][1], x[1][2] - x[0][2]];
    let b = [x[2][0] - x[0][0], x[2][1] - x[0][1], x[2][2] - x[0][2]];
    let c = [x[3][0] - x[0][0], x[3][1] - x[0][1], x[3][2] - x[0][2]];
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}
