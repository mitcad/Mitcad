// SPDX-License-Identifier: MIT
//! The weld of a mesh that is closed as it is (every edge on two triangles)
//! and that welding every vertex into the nearest one within the tolerance
//! would open or make non-manifold: only its short edges collapse, so that
//! it stays closed. Convert Mesh's Faceted solid (mitcad#3339) and Repair
//! Mesh (mitcad#6190) weld such a mesh so.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use mitcad_vec3::{cross, dot, norm, sub};

use super::Point;

/// What [`collapse_short_edges`] made of a mesh.
pub(crate) struct Collapsed {
    /// The points left, in the order of the mesh's.
    pub points: Vec<Point>,
    /// The triangles left, on those points.
    pub triangles: Vec<[u32; 3]>,
    /// Each triangle's number in the mesh.
    pub source: Vec<usize>,
    /// Each of the mesh's vertices' point in `points`.
    pub vertex: Vec<u32>,
    /// How many edges collapsed (each took two triangles).
    pub collapsed: usize,
}

/// Short edges collapsed (mitcad#3339) in a mesh whose every edge is on two
/// triangles, shortest first: an edge no longer than `tolerance` becomes one
/// vertex, the first of its two staying where it is (the other if the first
/// may not), while
/// - its two corners have no neighbour in common but the third corners of
///   the two triangles on it, and those two corners do not make a triangle
///   with each of them (the link condition: otherwise the collapse would
///   make an edge of more than two triangles, or pinch the surface);
/// - no triangle that moves turns over or loses its area;
/// - every vertex welded into the staying one lies within `tolerance` of
///   it.
///
/// The two triangles on the edge leave; every other edge stays on two
/// triangles.
pub(crate) fn collapse_short_edges(
    points: &[Point],
    triangles: &[[u32; 3]],
    tolerance: f64,
) -> Collapsed {
    let mut tris = triangles.to_vec();
    let mut alive = vec![true; tris.len()];
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); points.len()];
    for (t, tri) in tris.iter().enumerate() {
        for &v in tri {
            around[v as usize].push(t as u32);
        }
    }
    let mut merged = vec![false; points.len()];
    // The vertex each merged one went into (which may merge later itself).
    let mut into: Vec<u32> = (0..points.len() as u32).collect();
    // How far the vertices welded into each vertex lie from it, at most.
    let mut reach = vec![0.0_f64; points.len()];
    let normal = |tri: [u32; 3]| {
        let [a, b, c] = tri.map(|v| points[v as usize]);
        cross(sub(b, a), sub(c, a))
    };
    // An edge to collapse, keyed by its length (whose bits order as the
    // length does) and its corners, the lower first.
    let short = |a: u32, b: u32| -> Option<Reverse<(u64, u32, u32)>> {
        let d = norm(sub(points[a as usize], points[b as usize]));
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        (d <= tolerance).then_some(Reverse((d.to_bits(), lo, hi)))
    };
    let mut queue: BinaryHeap<Reverse<(u64, u32, u32)>> = tris
        .iter()
        .flat_map(|tri| (0..3).filter_map(move |k| short(tri[k], tri[(k + 1) % 3])))
        .collect();
    let mut collapsed = 0;
    while let Some(Reverse((bits, a, b))) = queue.pop() {
        if merged[a as usize] || merged[b as usize] {
            continue;
        }
        for v in [a, b] {
            around[v as usize].retain(|&t| alive[t as usize]);
        }
        let on: Vec<u32> = around[a as usize]
            .iter()
            .copied()
            .filter(|&t| tris[t as usize].contains(&b))
            .collect();
        let [first, second] = on[..] else {
            continue;
        };
        let third = |t: u32| tris[t as usize].into_iter().find(|&v| v != a && v != b);
        let (Some(c), Some(e)) = (third(first), third(second)) else {
            continue;
        };
        if c == e {
            continue;
        }
        let ring = |v: u32| -> HashSet<u32> {
            around[v as usize]
                .iter()
                .flat_map(|&t| tris[t as usize])
                .filter(|&w| w != v)
                .collect()
        };
        let ring_b = ring(b);
        if ring(a)
            .iter()
            .any(|w| *w != c && *w != e && ring_b.contains(w))
        {
            continue;
        }
        let with_c_and_e = |v: u32| {
            around[v as usize].iter().any(|&t| {
                let tri = tris[t as usize];
                tri.contains(&c) && tri.contains(&e)
            })
        };
        if with_c_and_e(a) && with_c_and_e(b) {
            continue;
        }
        let d = f64::from_bits(bits);
        let Some((stay, gone, moved)) = [(a, b), (b, a)].into_iter().find_map(|(stay, gone)| {
            if d + reach[gone as usize] > tolerance {
                return None;
            }
            let moved: Vec<u32> = around[gone as usize]
                .iter()
                .copied()
                .filter(|&t| !tris[t as usize].contains(&stay))
                .collect();
            let turns = moved.iter().any(|&t| {
                let old = tris[t as usize];
                let new = old.map(|v| if v == gone { stay } else { v });
                dot(normal(old), normal(new)) <= 0.0
            });
            (!turns).then_some((stay, gone, moved))
        }) else {
            continue;
        };
        alive[first as usize] = false;
        alive[second as usize] = false;
        for &t in &moved {
            for v in &mut tris[t as usize] {
                if *v == gone {
                    *v = stay;
                }
            }
        }
        around[gone as usize].clear();
        around[stay as usize].extend(moved);
        around[stay as usize].retain(|&t| alive[t as usize]);
        merged[gone as usize] = true;
        into[gone as usize] = stay;
        reach[stay as usize] = reach[stay as usize].max(d + reach[gone as usize]);
        collapsed += 1;
        // The staying vertex's edges again: its neighbours changed.
        for &t in &around[stay as usize] {
            for v in tris[t as usize] {
                if v != stay {
                    queue.extend(short(stay, v));
                }
            }
        }
    }
    let mut index = vec![u32::MAX; points.len()];
    let mut kept = Vec::with_capacity(points.len() - collapsed);
    for (v, p) in points.iter().enumerate() {
        if !merged[v] {
            index[v] = kept.len() as u32;
            kept.push(*p);
        }
    }
    let vertex = (0..points.len() as u32)
        .map(|v| {
            let mut at = v;
            while into[at as usize] != at {
                at = into[at as usize];
            }
            index[at as usize]
        })
        .collect();
    let source: Vec<usize> = (0..tris.len()).filter(|&t| alive[t]).collect();
    let triangles = source
        .iter()
        .map(|&t| tris[t].map(|v| index[v as usize]))
        .collect();
    Collapsed {
        points: kept,
        triangles,
        source,
        vertex,
        collapsed,
    }
}
