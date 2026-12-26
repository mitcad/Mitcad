// SPDX-License-Identifier: MIT
//! Structured tet10 meshes built as plain data (mitcad#1335: the solver's
//! tests need no mesher and no kernel). A box of `n` cells in parameter
//! space (u, v, w) ∈ [0, 1]³ is cut into six tetrahedra per cell (Kuhn's
//! subdivision, the same in every cell, so the mesh is conforming) and
//! mapped to space by a function.
//!
//! Tags: faces 0 (u = 0), 1 (u = 1), 2 (v = 0), 3 (v = 1), 4 (w = 0),
//! 5 (w = 1); the twelve edges `10 + 4 · axis + corner` (axis 0: along u,
//! corner: bit 0 the lower of the other two parameters at 1, bit 1 the
//! higher); the eight vertices `bit 0: u, bit 1: v, bit 2: w`.

#![allow(dead_code)]

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::{BoundaryEdge, BoundaryFace, Mesh, TaggedVertex, Tet10};

/// How the mid-edge nodes are placed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MidNodes {
    /// On the mapped curve (curved elements where the map bends).
    Mapped,
    /// Halfway between the corners (straight-sided elements).
    Straight,
}

/// A mapped structured mesh of one body.
pub fn mapped(n: [usize; 3], mid: MidNodes, map: impl Fn([f64; 3]) -> [f64; 3]) -> Mesh {
    mapped_from([0; 3], n, mid, map)
}

/// [`mapped`] with the cells cut outwards from the grid plane `from` of each
/// axis: from the middle, every cell at a corner of the box is cut through that
/// corner. A map that rounds the corners off (a square to a disc) needs it: an
/// element with both rims of a corner would be folded flat there.
pub fn mapped_from(
    from: [usize; 3],
    n: [usize; 3],
    mid: MidNodes,
    map: impl Fn([f64; 3]) -> [f64; 3],
) -> Mesh {
    let size = [2 * n[0] + 1, 2 * n[1] + 1, 2 * n[2] + 1];
    let index = |p: [usize; 3]| p[0] + size[0] * (p[1] + size[1] * p[2]);
    let parameter = |p: [usize; 3]| {
        [
            p[0] as f64 / (2 * n[0]) as f64,
            p[1] as f64 / (2 * n[1]) as f64,
            p[2] as f64 / (2 * n[2]) as f64,
        ]
    };
    let mut nodes = vec![[0.0; 3]; size[0] * size[1] * size[2]];
    for k in 0..size[2] {
        for j in 0..size[1] {
            for i in 0..size[0] {
                let p = [i, j, k];
                let odd: Vec<usize> = (0..3).filter(|&a| p[a] % 2 == 1).collect();
                nodes[index(p)] = if mid == MidNodes::Straight && !odd.is_empty() {
                    let mut low = p;
                    let mut high = p;
                    for &a in &odd {
                        low[a] -= 1;
                        high[a] += 1;
                    }
                    let a = map(parameter(low));
                    let b = map(parameter(high));
                    [
                        (a[0] + b[0]) / 2.0,
                        (a[1] + b[1]) / 2.0,
                        (a[2] + b[2]) / 2.0,
                    ]
                } else {
                    map(parameter(p))
                };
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
                let cell = [a, b, c];
                // The cell's corner nearest `from`, and the one across it.
                let near: [usize; 3] =
                    std::array::from_fn(|k| 2 * (cell[k] + usize::from(cell[k] < from[k])));
                let far: [usize; 3] =
                    std::array::from_fn(|k| 2 * (cell[k] + usize::from(cell[k] >= from[k])));
                for order in permutations {
                    let mut corners = [near; 4];
                    for step in 0..3 {
                        corners[step + 1] = corners[step];
                        corners[step + 1][order[step]] = far[order[step]];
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
                        let m = [
                            (corners[*p][0] + corners[*q][0]) / 2,
                            (corners[*p][1] + corners[*q][1]) / 2,
                            (corners[*p][2] + corners[*q][2]) / 2,
                        ];
                        element[4 + edge] = index(m);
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
    let mut edges = Vec::new();
    for axis in 0..3 {
        let others = [(axis + 1) % 3, (axis + 2) % 3];
        let (low, high) = (others[0].min(others[1]), others[0].max(others[1]));
        for corner in 0..4 {
            for step in 0..n[axis] {
                let mut p = [0; 3];
                p[low] = if corner & 1 == 1 { 2 * n[low] } else { 0 };
                p[high] = if corner & 2 == 2 { 2 * n[high] } else { 0 };
                let mut segment = [0; 3];
                for (offset, node) in segment.iter_mut().enumerate() {
                    p[axis] = 2 * step + offset;
                    *node = index(p);
                }
                edges.push(BoundaryEdge {
                    nodes: segment,
                    edge: (10 + 4 * axis + corner) as u32,
                });
            }
        }
    }
    let vertices = (0..8)
        .map(|corner: usize| TaggedVertex {
            node: index([
                if corner & 1 == 1 { 2 * n[0] } else { 0 },
                if corner & 2 == 2 { 2 * n[1] } else { 0 },
                if corner & 4 == 4 { 2 * n[2] } else { 0 },
            ]),
            vertex: corner as u32,
        })
        .collect();
    Mesh {
        nodes,
        elements,
        faces,
        edges,
        vertices,
    }
}

/// A box from the origin to `size`, straight-sided elements.
pub fn block(size: [f64; 3], n: [usize; 3]) -> Mesh {
    mapped(n, MidNodes::Straight, |p| {
        [p[0] * size[0], p[1] * size[1], p[2] * size[2]]
    })
}

/// A part of a thick tube about Z: radii `inner` to `outer` (parameter u),
/// angles 0 to `sweep` (v), height 0 to `height` (w); mid nodes on the
/// arcs.
pub fn tube(inner: f64, outer: f64, sweep: f64, height: f64, n: [usize; 3]) -> Mesh {
    mapped(n, MidNodes::Mapped, |p| {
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

/// The nodes on face `tag`.
pub fn face_nodes(mesh: &Mesh, tag: u32) -> Vec<usize> {
    let mut nodes: Vec<usize> = mesh
        .faces
        .iter()
        .filter(|face| face.face == tag)
        .flat_map(|face| mesh.face_nodes(face))
        .collect();
    nodes.sort_unstable();
    nodes.dedup();
    nodes
}
