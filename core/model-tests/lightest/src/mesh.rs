// SPDX-License-Identifier: MIT
//! Bodies of cube cells as plain-data tet10 meshes, six tetrahedra a cell
//! (Kuhn's subdivision, the same in every cell, so that the mesh conforms).

use std::collections::HashMap;

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::{BoundaryEdge, BoundaryFace, Material, Mesh, Tet10};

/// Steel of the given yield strength, MPa.
pub fn steel(yield_strength: f64) -> Material {
    Material {
        name: "Steel".to_owned(),
        youngs_modulus: Some(210_000.0),
        poisson_ratio: Some(0.3),
        density: Some(7.85e-9),
        yield_strength: Some(yield_strength),
    }
}

const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|d| a[d] - b[d])
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The node at `p` (in half cells of side `h`), made when it is new.
fn node_at(
    mesh: &mut Mesh,
    index: &mut HashMap<[usize; 3], usize>,
    h: f64,
    p: [usize; 3],
) -> usize {
    *index.entry(p).or_insert_with(|| {
        mesh.nodes.push(p.map(|v| 0.5 * h * v as f64));
        mesh.nodes.len() - 1
    })
}

/// The cells of `cells` that `solid` keeps, cubes of side `h` from the
/// origin. `tag` names each boundary triangle by its centre and the axis and
/// side it faces (`(0, false)`: towards −X). The edge from the origin along Z
/// has the tag 0.
pub fn body(
    cells: [usize; 3],
    h: f64,
    solid: &dyn Fn([usize; 3]) -> bool,
    tag: &dyn Fn([f64; 3], (usize, bool)) -> u32,
) -> Mesh {
    let mut mesh = Mesh::default();
    let mut index: HashMap<[usize; 3], usize> = HashMap::new();
    // The faces of one element so far, by their corners.
    let mut open: HashMap<[usize; 3], (usize, usize)> = HashMap::new();
    for k in 0..cells[2] {
        for j in 0..cells[1] {
            for i in 0..cells[0] {
                if !solid([i, j, k]) {
                    continue;
                }
                for order in ORDERS {
                    let mut corners = [[2 * i, 2 * j, 2 * k]; 4];
                    for step in 0..3 {
                        corners[step + 1] = corners[step];
                        corners[step + 1][order[step]] += 2;
                    }
                    let x = corners.map(|p| p.map(|v| v as f64));
                    if dot(cross(sub(x[1], x[0]), sub(x[2], x[0])), sub(x[3], x[0])) < 0.0 {
                        corners.swap(1, 2);
                    }
                    let mut nodes = [0; 10];
                    for (local, p) in corners.iter().enumerate() {
                        nodes[local] = node_at(&mut mesh, &mut index, h, *p);
                    }
                    for (e, ends) in TET10_EDGES.iter().enumerate() {
                        let (a, b) = (corners[ends[0]], corners[ends[1]]);
                        let middle = std::array::from_fn(|d| (a[d] + b[d]) / 2);
                        nodes[4 + e] = node_at(&mut mesh, &mut index, h, middle);
                    }
                    let element = mesh.elements.len();
                    mesh.elements.push(Tet10 { nodes, body: 0 });
                    for (local, face) in TET10_FACES.iter().enumerate() {
                        let mut key = [nodes[face[0]], nodes[face[1]], nodes[face[2]]];
                        key.sort_unstable();
                        // One that two elements share is inside.
                        if open.remove(&key).is_none() {
                            open.insert(key, (element, local));
                        }
                    }
                }
            }
        }
    }
    let mut boundary: Vec<(usize, usize)> = open.into_values().collect();
    boundary.sort_unstable();
    for (element, local) in boundary {
        let face = TET10_FACES[local];
        let nodes = mesh.elements[element].nodes;
        let x = [face[0], face[1], face[2]].map(|n| mesh.nodes[nodes[n]]);
        let normal = cross(sub(x[1], x[0]), sub(x[2], x[0]));
        let axis = (0..3)
            .max_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))
            .unwrap_or(0);
        let centre = std::array::from_fn(|d| (x[0][d] + x[1][d] + x[2][d]) / 3.0);
        mesh.faces.push(BoundaryFace {
            element,
            local,
            face: tag(centre, (axis, normal[axis] > 0.0)),
        });
    }
    for k in 0..cells[2] {
        let ends = [0, 1, 2].map(|half| index.get(&[0, 0, 2 * k + half]).copied());
        if let [Some(a), Some(b), Some(c)] = ends {
            mesh.edges.push(BoundaryEdge {
                nodes: [a, b, c],
                edge: 0,
            });
        }
    }
    mesh
}

/// The tags of a box's faces: 0 (−X), 1 (+X), 2 (−Y), 3 (+Y), 4 (−Z), 5 (+Z).
pub fn side((axis, high): (usize, bool)) -> u32 {
    (2 * axis + usize::from(high)) as u32
}
