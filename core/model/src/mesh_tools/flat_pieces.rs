// SPDX-License-Identifier: MIT
//! Closed pieces of a mesh that enclose no volume (mitcad#6190): a wall
//! thinner than the weld tolerance pressed into two layers of triangles, or
//! a flat open piece whose rim was filled in its own plane.

use mitcad_vec3::{cross, dot, sub};

use super::{TriangleMesh, area, corners, edge_key, edge_triangles, size, unit_normal};

/// Whether a closed piece of signed `volume` (mm³), of a mesh whose box has
/// the `diagonal` (mm), encloses nothing: no more than rounding leaves.
/// Convert Mesh's Faceted solid refuses such a piece, Repair Mesh removes
/// it where it is flat.
pub(crate) fn encloses_nothing(volume: f64, diagonal: f64) -> bool {
    volume.abs() <= 1e-12 * diagonal.powi(3)
}

/// The triangles on closed pieces (joined across edges of two triangles,
/// none of their edges open) that enclose nothing and are flat (every
/// corner within `tolerance` along the largest triangle's normal), and how
/// many such pieces there are. A piece that is not flat stays, also when
/// its volume is none: a surface that crosses itself can enclose as much
/// one way round as the other. In a mesh of nothing else none is found:
/// taking them out would leave no mesh.
pub(crate) fn flat_pieces(mesh: &TriangleMesh, tolerance: f64) -> (Vec<bool>, usize) {
    let n = mesh.triangles.len();
    let edges = edge_triangles(&mesh.triangles);
    let used: Vec<_> = mesh
        .triangles
        .iter()
        .flatten()
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let diagonal = size(&used);
    // Corners in one plane lie off it by what rounding leaves.
    let thin = tolerance.max(1e-9 * diagonal);
    let mut flat = vec![false; n];
    let mut count = 0;
    let mut seen = vec![false; n];
    for seed in 0..n {
        if seen[seed] {
            continue;
        }
        seen[seed] = true;
        let mut piece = vec![seed];
        let mut closed = true;
        let mut next = 0;
        while next < piece.len() {
            let tri = mesh.triangles[piece[next]];
            next += 1;
            for k in 0..3 {
                let on = &edges[&edge_key(tri[k], tri[(k + 1) % 3])];
                if on.len() != 2 {
                    closed = false;
                    continue;
                }
                for &other in on {
                    if !seen[other] {
                        seen[other] = true;
                        piece.push(other);
                    }
                }
            }
        }
        if !closed {
            continue;
        }
        // About a corner of the piece, to keep the sum's error small.
        let origin = corners(mesh, seed)[0];
        let volume: f64 = piece
            .iter()
            .map(|&t| {
                let p = corners(mesh, t).map(|q| sub(q, origin));
                dot(p[0], cross(p[1], p[2])) / 6.0
            })
            .sum();
        if !encloses_nothing(volume, diagonal) {
            continue;
        }
        let largest = piece
            .iter()
            .copied()
            .max_by(|&a, &b| area(&corners(mesh, a)).total_cmp(&area(&corners(mesh, b))))
            .unwrap_or(seed);
        let normal = unit_normal(&corners(mesh, largest));
        let (low, high) = piece
            .iter()
            .flat_map(|&t| corners(mesh, t))
            .map(|p| dot(sub(p, origin), normal))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), d| {
                (low.min(d), high.max(d))
            });
        if high - low > thin {
            continue;
        }
        for &t in &piece {
            flat[t] = true;
        }
        count += 1;
    }
    if flat.iter().all(|&f| f) {
        return (vec![false; n], 0);
    }
    (flat, count)
}
