// SPDX-License-Identifier: MIT
//! Walls whose thickness the voxels round (mitcad#6634).
//!
//! A voxel belongs to a body when its centre lies inside, so a flat wall
//! across an axis comes out a whole number of voxels thick, and its bending
//! stiffness goes with the cube of that. One wall rounded up and another
//! rounded down can leave the bodies' volume as it was
//! ([`super::body_volumes`]), so the walls are measured one by one: rays
//! through the voxels' centres along each axis, from a flat face to the next.

use std::collections::BTreeMap;

use mitcad_vec3::Vec3;

use super::grid::{self, VoxelGrid};
use crate::setup::StaticProblem;

/// How far a wall's thickness on the voxels may be from its own: by a tenth
/// a third of its bending stiffness.
const TOLD: f64 = 0.05;
/// A wall is at least this many times its thickness squared large; a rib's
/// end or a step is none.
const WALL: f64 = 4.0;

/// The wall the voxels change the most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundedWall {
    /// Its thickness (mm).
    pub thickness: f64,
    /// Its thickness on the voxels (mm); 0: no voxel is in it.
    pub on_voxels: f64,
}

/// A ray's crossing of a body's surface.
#[derive(Clone, Copy)]
struct Crossing {
    at: f64,
    /// Whether the ray enters the body here.
    enters: bool,
    /// Whether the surface lies square to the ray.
    flat: bool,
}

/// The flat wall across an axis whose thickness on the voxels is the
/// furthest from its own, when any is more than 5 % off.
pub fn rounded_wall(problem: &StaticProblem, grid: &VoxelGrid) -> Option<RoundedWall> {
    // Rays by their wall: its thickness in thousandths of a voxel and the
    // voxels it has.
    let mut walls: BTreeMap<(u64, usize), (f64, usize)> = BTreeMap::new();
    let surface = grid::body_surfaces(&problem.mesh, problem.bodies.len()).concat();
    for axis in 0..3 {
        // The centres before a place along the axis.
        let before = |at: f64| ((at - grid.origin[axis]) / grid.size - 0.5).ceil().max(0.0);
        for ray in crossings(grid, &surface, axis) {
            for pair in whole(ray, grid.size).windows(2) {
                let [from, to] = [pair[0], pair[1]];
                if !(from.enters && from.flat && !to.enters && to.flat) {
                    continue;
                }
                let thickness = to.at - from.at;
                let voxels = (before(to.at) - before(from.at)) as usize;
                let key = ((1000.0 * thickness / grid.size).round() as u64, voxels);
                walls.entry(key).or_insert((thickness, 0)).1 += 1;
            }
        }
    }
    let stiffness = |wall: &RoundedWall| (wall.on_voxels / wall.thickness).powi(3) - 1.0;
    walls
        .into_iter()
        .filter(|(_, (thickness, rays))| {
            *rays as f64 * grid.size.powi(2) >= WALL * thickness.powi(2)
        })
        .map(|((_, voxels), (thickness, _))| RoundedWall {
            thickness,
            on_voxels: voxels as f64 * grid.size,
        })
        .filter(|wall| (wall.on_voxels / wall.thickness - 1.0).abs() > TOLD)
        .max_by(|a, b| stiffness(a).abs().total_cmp(&stiffness(b).abs()))
}

/// A ray's crossings in order, without those where it goes from one body
/// straight into another: the two are one wall.
fn whole(mut ray: Vec<Crossing>, size: f64) -> Vec<Crossing> {
    ray.sort_unstable_by(|p, q| p.at.total_cmp(&q.at));
    let mut kept: Vec<Crossing> = Vec::with_capacity(ray.len());
    for crossing in ray {
        match kept.last() {
            Some(last)
                if last.enters != crossing.enters && crossing.at - last.at <= 1e-3 * size =>
            {
                kept.pop();
            }
            _ => kept.push(crossing),
        }
    }
    kept
}

/// The crossings of a surface by the rays along `axis` through the voxels'
/// centres, nudged off the triangles' edges as [`grid::inside`]'s are.
fn crossings(grid: &VoxelGrid, surface: &[[Vec3; 3]], axis: usize) -> Vec<Vec<Crossing>> {
    let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
    let h = grid.size;
    let (across, along) = (grid.cells[u], grid.cells[v]);
    let start = [
        grid.origin[u] + 0.5 * h + h * 1.234_567e-7,
        grid.origin[v] + 0.5 * h + h * 0.765_432_1e-7,
    ];
    let mut rays: Vec<Vec<Crossing>> = vec![Vec::new(); across * along];
    for triangle in surface {
        let [a, b, c] = triangle.map(|p| [p[u], p[v], p[axis]]);
        // Twice the triangle's area seen along the axis: above zero where it
        // faces up the axis, so that the ray leaves the body.
        let facing = turn(a, b, [c[0], c[1]]);
        if facing == 0.0 || !facing.is_finite() {
            continue;
        }
        let rows = |d: usize, count: usize| {
            let low = a[d].min(b[d]).min(c[d]);
            let high = a[d].max(b[d]).max(c[d]);
            let from = ((low - start[d]) / h).ceil().max(0.0);
            let to = ((high - start[d]) / h).floor();
            if to < from {
                0..0
            } else {
                (from as usize).min(count)..(to as usize + 1).min(count)
            }
        };
        let [low, high] = [a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2])];
        for j in rows(1, along) {
            for i in rows(0, across) {
                let p = [start[0] + i as f64 * h, start[1] + j as f64 * h];
                let shares = [turn(b, c, p), turn(c, a, p), turn(a, b, p)].map(|w| w / facing);
                if shares.iter().any(|w| *w <= 0.0) {
                    continue;
                }
                rays[i + across * j].push(Crossing {
                    at: shares[0] * a[2] + shares[1] * b[2] + shares[2] * c[2],
                    enters: facing < 0.0,
                    flat: high - low <= 1e-6 * h,
                });
            }
        }
    }
    rays
}

/// Twice the signed area of the triangle of `a`, `b` and `p` in the plane
/// across the rays.
fn turn(a: Vec3, b: Vec3, p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}
