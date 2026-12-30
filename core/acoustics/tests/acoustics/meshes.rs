// SPDX-License-Identifier: MIT
//! Meshes of the exact cases.

use std::collections::HashMap;

use mitcad_acoustics::cavity::TET_FACES;
use mitcad_acoustics::{AirFace, AirMesh, Surface, Vector, Walls};

/// Whether two numbers are the same within `part` of the second.
pub fn near(found: f64, wanted: f64, part: f64) -> bool {
    (found - wanted).abs() <= part * wanted.abs()
}

/// A block of `cells` from the origin to `size`, each cell six tetrahedra
/// (Kuhn's division). `region` gives a cell's region by its middle, none
/// where there is no air; `group` a surface triangle's by its middle and the
/// axis it is square to.
pub fn block(
    size: Vector,
    cells: [usize; 3],
    region: &dyn Fn(Vector) -> Option<u32>,
    group: &dyn Fn(Vector, usize) -> u32,
) -> AirMesh {
    let step = [0, 1, 2].map(|axis| size[axis] / cells[axis] as f64);
    let mut mesh = AirMesh::default();
    // Nodes by their places in half cells.
    let mut names: HashMap<[usize; 3], u32> = HashMap::new();
    for cell in 0..cells.iter().product::<usize>() {
        let at = [
            cell % cells[0],
            cell / cells[0] % cells[1],
            cell / cells[0] / cells[1],
        ];
        let middle = [0, 1, 2].map(|axis| (at[axis] as f64 + 0.5) * step[axis]);
        let Some(region) = region(middle) else {
            continue;
        };
        for ([a, b], odd) in [
            ([0, 1], false),
            ([1, 2], false),
            ([2, 0], false),
            ([0, 2], true),
            ([2, 1], true),
            ([1, 0], true),
        ] {
            let mut corners = [at.map(|v| 2 * v); 4];
            corners[1][a] += 2;
            corners[2][a] += 2;
            corners[2][b] += 2;
            corners[3] = corners[3].map(|v| v + 2);
            if odd {
                corners.swap(1, 2);
            }
            let mut places = corners.to_vec();
            for [one, other] in [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]] {
                let (one, other) = (corners[one], corners[other]);
                places.push([0, 1, 2].map(|axis| (one[axis] + other[axis]) / 2));
            }
            let mut tet = [0; 10];
            for (node, place) in tet.iter_mut().zip(places) {
                *node = *names.entry(place).or_insert_with(|| {
                    let node = [0, 1, 2].map(|axis| 0.5 * place[axis] as f64 * step[axis]);
                    mesh.nodes.push(node);
                    mesh.nodes.len() as u32 - 1
                });
            }
            mesh.tets.push(tet);
            mesh.regions.push(region);
        }
    }
    // The faces that one element alone has.
    let mut sides: HashMap<[u32; 3], Vec<(u32, u8)>> = HashMap::new();
    for (tet, nodes) in mesh.tets.iter().enumerate() {
        for (side, face) in TET_FACES.iter().enumerate() {
            let mut corners = [face[0], face[1], face[2]].map(|local| nodes[local]);
            corners.sort_unstable();
            sides
                .entry(corners)
                .or_default()
                .push((tet as u32, side as u8));
        }
    }
    for (corners, of) in sides {
        if let [(tet, side)] = of[..] {
            let [a, b, c] = corners.map(|node| mesh.nodes[node as usize]);
            let middle = [0, 1, 2].map(|axis| (a[axis] + b[axis] + c[axis]) / 3.0);
            let axis = (0..3)
                .find(|axis| a[*axis] == b[*axis] && b[*axis] == c[*axis])
                .expect("a face square to an axis");
            mesh.faces.push(AirFace {
                tet,
                side,
                group: group(middle, axis),
            });
        }
    }
    mesh.faces.sort_by_key(|face| (face.tet, face.side));
    mesh
}

/// A flat sheet at height `z` with a mode of such a shape along z.
pub fn sheet(
    size: [f64; 2],
    cells: [usize; 2],
    z: f64,
    shape: &dyn Fn(f64, f64) -> f64,
) -> (Walls, Vec<Vector>) {
    let mut walls = Walls::default();
    let mut moved = Vec::new();
    let row = cells[0] as u32 + 1;
    for j in 0..=cells[1] {
        for i in 0..=cells[0] {
            let x = size[0] * i as f64 / cells[0] as f64;
            let y = size[1] * j as f64 / cells[1] as f64;
            walls.nodes.push([x, y, z]);
            moved.push([0.0, 0.0, shape(x, y)]);
            if i < cells[0] && j < cells[1] {
                let a = j as u32 * row + i as u32;
                walls.triangles.push([a, a + 1, a + row + 1]);
                walls.triangles.push([a, a + row + 1, a + row]);
            }
        }
    }
    (walls, moved)
}

/// A sphere of such a radius: an icosahedron whose triangles are divided in
/// four `rounds` times, 20 · 4^rounds of them; the group of each by its
/// middle.
pub fn sphere(radius: f64, rounds: usize, group: &dyn Fn(Vector) -> u32) -> Surface {
    let p = (1.0 + 5f64.sqrt()) / 2.0;
    let mut nodes: Vec<Vector> = vec![
        [-1.0, p, 0.0],
        [1.0, p, 0.0],
        [-1.0, -p, 0.0],
        [1.0, -p, 0.0],
        [0.0, -1.0, p],
        [0.0, 1.0, p],
        [0.0, -1.0, -p],
        [0.0, 1.0, -p],
        [p, 0.0, -1.0],
        [p, 0.0, 1.0],
        [-p, 0.0, -1.0],
        [-p, 0.0, 1.0],
    ];
    #[rustfmt::skip]
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..rounds {
        let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
        let mut finer = Vec::with_capacity(4 * triangles.len());
        for [a, b, c] in triangles {
            let mut middle = |one: u32, other: u32| {
                *middles
                    .entry((one.min(other), one.max(other)))
                    .or_insert_with(|| {
                        let (p, q) = (nodes[one as usize], nodes[other as usize]);
                        nodes.push([0, 1, 2].map(|axis| 0.5 * (p[axis] + q[axis])));
                        nodes.len() as u32 - 1
                    })
            };
            let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
            finer.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        triangles = finer;
        for node in &mut nodes {
            *node = on_sphere(*node, 1.0);
        }
    }
    for node in &mut nodes {
        *node = on_sphere(*node, radius);
    }
    grouped(nodes, triangles, group)
}

fn on_sphere(p: Vector, radius: f64) -> Vector {
    let size = p.iter().map(|v| v * v).sum::<f64>().sqrt();
    p.map(|v| v * radius / size)
}

fn grouped(nodes: Vec<Vector>, triangles: Vec<[u32; 3]>, group: &dyn Fn(Vector) -> u32) -> Surface {
    let mut surface = Surface {
        groups: vec![0; triangles.len()],
        nodes,
        triangles,
    };
    surface.groups = (0..surface.triangles.len())
        .map(|triangle| group(surface.centroid(triangle)))
        .collect();
    surface
}

/// A sphere of radius 1 of rings about z with edges of about `edge`, one of
/// them the rim of a cap `half` (rad) wide: the cap's group is 1, the
/// rest's 0.
pub fn capped_sphere(half: f64, edge: f64) -> Surface {
    use std::f64::consts::{PI, TAU};
    let mut angles = vec![0.0];
    for (from, to) in [(0.0, half), (half, PI)] {
        let rows = ((to - from) / edge).ceil().max(1.0) as usize;
        angles.extend((1..=rows).map(|row| from + (to - from) * row as f64 / rows as f64));
    }
    let last = angles.len() - 1;
    let mut nodes: Vec<Vector> = Vec::new();
    let mut rings: Vec<(u32, u32)> = Vec::new();
    for (ring, angle) in angles.iter().enumerate() {
        let wide = angle.sin();
        // Fours, so that both planes through z are planes of symmetry.
        let count = if ring == 0 || ring == last {
            1
        } else {
            4 * ((TAU * wide / edge / 4.0).round() as u32).max(1)
        };
        rings.push((nodes.len() as u32, count));
        for at in 0..count {
            let around = TAU * f64::from(at) / f64::from(count);
            nodes.push([wide * around.cos(), wide * around.sin(), angle.cos()]);
        }
    }
    let mut triangles = Vec::new();
    for pair in rings.windows(2) {
        let [(a, m), (b, n)] = [pair[0], pair[1]];
        let (mut i, mut j) = (0, 0);
        while (m > 1 && i < m) || (n > 1 && j < n) {
            // The ring that is behind goes on.
            let below = m == 1 || (n > 1 && j < n && (i >= m || (j + 1) * m <= (i + 1) * n));
            if below {
                triangles.push([a + i % m, b + j % n, b + (j + 1) % n]);
                j += 1;
            } else {
                triangles.push([a + i % m, b + j % n, a + (i + 1) % m]);
                i += 1;
            }
        }
    }
    grouped(nodes, triangles, &|p| {
        let size = p.iter().map(|v| v * v).sum::<f64>().sqrt();
        u32::from(p[2] / size > half.cos())
    })
}

/// A box about the origin with square-ish faces of about `edge`; the group
/// by a triangle's middle.
pub fn box_surface(size: Vector, edge: f64, group: &dyn Fn(Vector) -> u32) -> Surface {
    let mut nodes: Vec<Vector> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let count = [u, v].map(|along| (size[along] / edge).ceil().max(1.0) as u32);
        for side in [-0.5, 0.5] {
            let first = nodes.len() as u32;
            for j in 0..=count[1] {
                for i in 0..=count[0] {
                    let mut node = [0.0; 3];
                    node[axis] = side * size[axis];
                    node[u] = size[u] * (f64::from(i) / f64::from(count[0]) - 0.5);
                    node[v] = size[v] * (f64::from(j) / f64::from(count[1]) - 0.5);
                    nodes.push(node);
                }
            }
            let row = count[0] + 1;
            for j in 0..count[1] {
                for i in 0..count[0] {
                    let a = first + j * row + i;
                    let (b, c, d) = (a + 1, a + row + 1, a + row);
                    if side > 0.0 {
                        triangles.extend([[a, b, c], [a, c, d]]);
                    } else {
                        triangles.extend([[a, c, b], [a, d, c]]);
                    }
                }
            }
        }
    }
    grouped(nodes, triangles, group)
}
