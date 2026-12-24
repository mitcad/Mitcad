// SPDX-License-Identifier: MIT
//! A quarter of a cylinder's cross-section, x ∈ [0, R], y ∈ [−R, 0] about
//! the origin, as one layer of tet10 elements between z = 0 and z = t
//! (plane strain with its z faces held), graded towards its lowest point
//! (0, −R), where it touches a plane.
//!
//! The section is the square (u, v) ∈ [0, 1] × [−1, 0] mapped by
//! `x = R u √(1 − v²/2)`, `y = R v √(1 − u²/2)` (the square's sides go to
//! the two radii and the arc; the corner (1, −1) to the arc's middle,
//! where the map's angle opens to 180°, so its cell is cut through that
//! corner). Each cell is cut into two triangles, each triangle's prism
//! into three tetrahedra (split by the nodes' numbers, so that neighbours
//! share their faces' diagonals). Mid nodes of edges on the arc lie on it.
//!
//! Face tags: 0 the radius x = 0 (the symmetry plane), 1 the radius y = 0
//! (where the load is applied), 2 the arc, 3 z = 0, 4 z = t.

use std::collections::HashMap;

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::{BoundaryFace, Mesh, Tet10};

/// `n` intervals from 0 to `total`, the first `first` long, each the
/// last's `q` times (q ≥ 1 found by bisection).
pub fn graded(first: f64, total: f64, n: usize) -> Vec<f64> {
    let sum = |q: f64| {
        if (q - 1.0).abs() < 1e-12 {
            first * n as f64
        } else {
            first * (q.powi(n as i32) - 1.0) / (q - 1.0)
        }
    };
    let (mut low, mut high) = (1.0, 2.0);
    while sum(high) < total {
        high *= 2.0;
    }
    for _ in 0..200 {
        let mid = 0.5 * (low + high);
        if sum(mid) < total {
            low = mid;
        } else {
            high = mid;
        }
    }
    let q = 0.5 * (low + high);
    let mut at = vec![0.0];
    let mut step = first;
    for _ in 0..n {
        let next = at.last().copied().unwrap_or(0.0) + step;
        at.push(next);
        step *= q;
    }
    let scale = total / at[n];
    at.iter_mut().for_each(|x| *x *= scale);
    at
}

/// The quarter section of radius `radius`, `thickness` thick, its elements
/// about `size` long at the touching point and `ratio` times longer from
/// one to the next.
pub fn quarter_disc(radius: f64, thickness: f64, size: f64, ratio: f64) -> Mesh {
    // Near (0, −R) the map stretches u by R/√2 and v by R.
    let count = |first: f64| {
        let mut n = 1;
        let mut sum = first;
        let mut step = first;
        while sum < 1.0 {
            step *= ratio;
            sum += step;
            n += 1;
        }
        n
    };
    let du = size * 2f64.sqrt() / radius;
    let dv = size / radius;
    let nu = count(du);
    let nv = count(dv);
    let us = graded(du, 1.0, nu);
    // v from −1 (the touching point) up to 0.
    let vs: Vec<f64> = graded(dv, 1.0, nv).iter().map(|s| s - 1.0).collect();
    let map = |u: f64, v: f64| {
        [
            radius * u * (1.0 - v * v / 2.0).max(0.0).sqrt(),
            radius * v * (1.0 - u * u / 2.0).max(0.0).sqrt(),
        ]
    };
    // The plane's corner nodes, then the layer above.
    let mut corners: Vec<[f64; 3]> = Vec::new();
    let plane = (nu + 1) * (nv + 1);
    for z in [0.0, thickness] {
        for v in &vs {
            for u in &us {
                let [x, y] = map(*u, *v);
                corners.push([x, y, z]);
            }
        }
    }
    let index = |i: usize, j: usize| i + (nu + 1) * j;
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    for j in 0..nv {
        for i in 0..nu {
            let (a, b, c, d) = (
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            );
            if i + 1 == nu && j == 0 {
                // The arc's middle at (i + 1, j): cut through it.
                triangles.push([a, b, d]);
                triangles.push([b, c, d]);
            } else {
                triangles.push([a, b, c]);
                triangles.push([a, c, d]);
            }
        }
    }
    let on_arc = |p: [f64; 3]| ((p[0] * p[0] + p[1] * p[1]).sqrt() - radius).abs() < 1e-9 * radius;
    let mut nodes = corners.clone();
    let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
    let mut elements = Vec::new();
    let mut faces = Vec::new();
    for triangle in &triangles {
        let mut prism = [0; 6];
        for k in 0..3 {
            prism[k] = triangle[k];
            prism[k + 3] = triangle[k] + plane;
        }
        // Three tetrahedra by the bottom nodes' numbers: the quad faces'
        // diagonals start at their lower-numbered bottom node.
        let mut order = [0usize, 1, 2];
        order.sort_by_key(|k| triangle[*k]);
        let [v0, v1, v2] = order.map(|k| prism[k]);
        let [w0, w1, w2] = order.map(|k| prism[k + 3]);
        for tet in [[v0, v1, v2, w2], [v0, v1, w1, w2], [v0, w0, w1, w2]] {
            let mut tet = tet;
            if signed_volume(tet.map(|n| corners[n])) < 0.0 {
                tet.swap(1, 2);
            }
            let mut element = [0; 10];
            element[..4].copy_from_slice(&tet);
            for (edge, [p, q]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (tet[*p], tet[*q]);
                let key = (a.min(b), a.max(b));
                let mid = *mids.entry(key).or_insert_with(|| {
                    let (pa, pb) = (corners[a], corners[b]);
                    let mut m = [0, 1, 2].map(|k| 0.5 * (pa[k] + pb[k]));
                    if on_arc(pa) && on_arc(pb) {
                        let r = (m[0] * m[0] + m[1] * m[1]).sqrt();
                        m[0] *= radius / r;
                        m[1] *= radius / r;
                    }
                    nodes.push(m);
                    nodes.len() - 1
                });
                element[4 + edge] = mid;
            }
            let number = elements.len();
            elements.push(Tet10 {
                nodes: element,
                body: 0,
            });
            for (local, face) in TET10_FACES.iter().enumerate() {
                let p = [face[0], face[1], face[2]].map(|l| corners[element[l]]);
                let all = |test: &dyn Fn([f64; 3]) -> bool| p.iter().all(|x| test(*x));
                let tag = if all(&|x| x[0].abs() < 1e-12) {
                    Some(0)
                } else if all(&|x| x[1].abs() < 1e-12) {
                    Some(1)
                } else if all(&on_arc) {
                    Some(2)
                } else if all(&|x| x[2].abs() < 1e-12) {
                    Some(3)
                } else if all(&|x| (x[2] - thickness).abs() < 1e-12) {
                    Some(4)
                } else {
                    None
                };
                if let Some(face) = tag {
                    faces.push(BoundaryFace {
                        element: number,
                        local,
                        face,
                    });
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

fn signed_volume(x: [[f64; 3]; 4]) -> f64 {
    let d = |i: usize| [0, 1, 2].map(|k| x[i][k] - x[0][k]);
    let (a, b, c) = (d(1), d(2), d(3));
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}
