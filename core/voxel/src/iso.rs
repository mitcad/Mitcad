// SPDX-License-Identifier: MIT
//! A cell grid's values as a closed surface (mitcad#3281, moved here for
//! mitcad#6076): a topology optimisation's densities at a threshold, a
//! flow's vortices at a strength.
//!
//! - **Iso-surface:** marching tetrahedra on the lattice of the voxels'
//!   centres, padded with one layer of empty voxels so that every surface
//!   closes; each cube of eight centres split into the six tetrahedra
//!   around its main diagonal (the Freudenthal–Kuhn split, the same in
//!   every cube, so neighbouring cubes' faces match). A centre counts as
//!   inside when its density is above the threshold; a surface vertex is
//!   interpolated on its edge, kept at least a twentieth of the edge from
//!   either end. The surface is closed and every edge has two triangles.
//! - **Smoothing:** Taubin's λ|μ smoothing (Taubin, "A signal processing
//!   approach to fair surface design", 1995), λ = 0.5, μ = −0.53, which
//!   smooths the voxels' steps without shrinking the shape.
//! - **Small pieces:** a closed piece enclosing less than eight voxels'
//!   volume (a speck of material or a pore) is dropped.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::grid::VoxelGrid;

/// A closed triangle surface, triangles counter-clockwise seen from
/// outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IsoSurface {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Pieces dropped as too small.
    pub dropped: usize,
}

impl IsoSurface {
    /// The volume the surface encloses.
    pub fn volume(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.points[i as usize]);
                v3::dot(a, v3::cross(b, c)) / 6.0
            })
            .sum()
    }

    /// Whether every edge is shared by exactly two triangles running along
    /// it in opposite directions.
    pub fn is_closed(&self) -> bool {
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &self.triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a == b {
                    return false;
                }
                *edges.entry((a, b)).or_insert(0) += 1;
            }
        }
        edges
            .iter()
            .all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
    }
}

/// The six tetrahedra of a cube around its diagonal from corner 0 to
/// corner 7 (corners by bits: 1 X, 2 Y, 4 Z).
const TETS: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 1, 5, 7],
    [0, 2, 3, 7],
    [0, 2, 6, 7],
    [0, 4, 5, 7],
    [0, 4, 6, 7],
];

/// The iso-surface of the voxels' `density` at `threshold`, smoothed by
/// `smoothing` Taubin steps.
pub fn iso_surface(
    grid: &VoxelGrid,
    density: &[f64],
    threshold: f64,
    smoothing: usize,
) -> IsoSurface {
    let [nx, ny, nz] = grid.cells;
    // The lattice of centres with one empty layer around.
    let dims = [nx + 2, ny + 2, nz + 2];
    let lattice = |i: usize, j: usize, k: usize| i + dims[0] * (j + dims[1] * k);
    let value = |i: usize, j: usize, k: usize| -> f64 {
        if i == 0 || j == 0 || k == 0 || i > nx || j > ny || k > nz {
            return 0.0;
        }
        density[grid.cell_index([i - 1, j - 1, k - 1])]
    };
    let position = |index: usize| -> Vec3 {
        let ijk = [
            index % dims[0],
            (index / dims[0]) % dims[1],
            index / (dims[0] * dims[1]),
        ];
        [0, 1, 2].map(|d| grid.origin[d] + (ijk[d] as f64 - 0.5) * grid.size)
    };
    let mut points: Vec<Vec3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut on_edge: HashMap<(usize, usize), u32> = HashMap::new();
    let mut vertex = |a: (usize, f64), b: (usize, f64), points: &mut Vec<Vec3>| -> u32 {
        let key = (a.0.min(b.0), a.0.max(b.0));
        *on_edge.entry(key).or_insert_with(|| {
            // a is inside (above the threshold), b outside.
            let t = ((a.1 - threshold) / (a.1 - b.1)).clamp(0.05, 0.95);
            points.push(v3::add_scaled(
                position(a.0),
                v3::sub(position(b.0), position(a.0)),
                t,
            ));
            (points.len() - 1) as u32
        })
    };
    for k in 0..=nz {
        for j in 0..=ny {
            for i in 0..=nx {
                let corners: [(usize, f64); 8] = std::array::from_fn(|c| {
                    let (di, dj, dk) = (c & 1, (c >> 1) & 1, (c >> 2) & 1);
                    (
                        lattice(i + di, j + dj, k + dk),
                        value(i + di, j + dj, k + dk),
                    )
                });
                let any_in = corners.iter().any(|c| c.1 > threshold);
                let any_out = corners.iter().any(|c| c.1 <= threshold);
                if !(any_in && any_out) {
                    continue;
                }
                for tet in TETS {
                    let v = tet.map(|c| corners[c]);
                    let inside: Vec<usize> = (0..4).filter(|&q| v[q].1 > threshold).collect();
                    let outside: Vec<usize> = (0..4).filter(|&q| v[q].1 <= threshold).collect();
                    if inside.is_empty() || outside.is_empty() {
                        continue;
                    }
                    // From the inside centres' middle to the outside's.
                    let middle = |list: &[usize]| {
                        let mut sum = [0.0; 3];
                        for &q in list {
                            sum = v3::add(sum, position(v[q].0));
                        }
                        v3::scale(sum, 1.0 / list.len() as f64)
                    };
                    let outward = v3::sub(middle(&outside), middle(&inside));
                    let mut made: Vec<[u32; 3]> = Vec::with_capacity(2);
                    match (inside.len(), outside.len()) {
                        (1, 3) => {
                            let a = v[inside[0]];
                            made.push([
                                vertex(a, v[outside[0]], &mut points),
                                vertex(a, v[outside[1]], &mut points),
                                vertex(a, v[outside[2]], &mut points),
                            ]);
                        }
                        (3, 1) => {
                            let b = v[outside[0]];
                            made.push([
                                vertex(v[inside[0]], b, &mut points),
                                vertex(v[inside[1]], b, &mut points),
                                vertex(v[inside[2]], b, &mut points),
                            ]);
                        }
                        _ => {
                            let (a, b) = (v[inside[0]], v[inside[1]]);
                            let (c, d) = (v[outside[0]], v[outside[1]]);
                            let ac = vertex(a, c, &mut points);
                            let ad = vertex(a, d, &mut points);
                            let bd = vertex(b, d, &mut points);
                            let bc = vertex(b, c, &mut points);
                            made.push([ac, ad, bd]);
                            made.push([ac, bd, bc]);
                        }
                    }
                    for mut t in made {
                        let [p, q, r] = t.map(|i| points[i as usize]);
                        let normal = v3::cross(v3::sub(q, p), v3::sub(r, p));
                        if v3::dot(normal, outward) < 0.0 {
                            t.swap(1, 2);
                        }
                        triangles.push(t);
                    }
                }
            }
        }
    }
    let mut surface = IsoSurface {
        points,
        triangles,
        dropped: 0,
    };
    taubin(&mut surface, smoothing);
    drop_small(&mut surface, 8.0 * grid.size.powi(3));
    surface
}

/// Taubin's λ|μ smoothing, `steps` times.
pub fn taubin(surface: &mut IsoSurface, steps: usize) {
    if steps == 0 || surface.points.is_empty() {
        return;
    }
    let neighbours = point_neighbours(surface);
    for _ in 0..steps {
        relax(&mut surface.points, &neighbours, 0.5);
        relax(&mut surface.points, &neighbours, -0.53);
    }
}

/// Laplacian smoothing, each step halfway to the neighbours' mean, that
/// takes no point farther than `reach` from where it was at first
/// (mitcad#6068): flat over the voxels' terraces without the shape
/// shrinking away.
pub fn flatten(surface: &mut IsoSurface, steps: usize, reach: f64) {
    let neighbours = point_neighbours(surface);
    let first = surface.points.clone();
    for _ in 0..steps {
        relax(&mut surface.points, &neighbours, 0.5);
        for (p, from) in surface.points.iter_mut().zip(&first) {
            *p = held_within(*p, *from, reach);
        }
    }
}

/// The points each point shares an edge with.
fn point_neighbours(surface: &IsoSurface) -> Vec<Vec<u32>> {
    let n = surface.points.len();
    let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in &surface.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if !neighbours[a as usize].contains(&b) {
                neighbours[a as usize].push(b);
            }
            if !neighbours[b as usize].contains(&a) {
                neighbours[b as usize].push(a);
            }
        }
    }
    neighbours
}

/// Every point moved by `factor` of the way to its neighbours' mean.
fn relax(points: &mut Vec<Vec3>, neighbours: &[Vec<u32>], factor: f64) {
    let moved: Vec<Vec3> = points
        .iter()
        .zip(neighbours)
        .map(|(&p, list)| {
            if list.is_empty() {
                return p;
            }
            let mut mean = [0.0; 3];
            for &j in list {
                mean = v3::add(mean, points[j as usize]);
            }
            let mean = v3::scale(mean, 1.0 / list.len() as f64);
            v3::add_scaled(p, v3::sub(mean, p), factor)
        })
        .collect();
    *points = moved;
}

/// `p`, or the point `reach` from `from` on the way to it when it is farther.
fn held_within(p: Vec3, from: Vec3, reach: f64) -> Vec3 {
    let away = v3::sub(p, from);
    let distance = v3::norm(away);
    if distance <= reach {
        p
    } else {
        v3::add_scaled(from, away, reach / distance)
    }
}

/// Drops the closed pieces enclosing less than `smallest` (in size).
fn drop_small(surface: &mut IsoSurface, smallest: f64) {
    let n = surface.points.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            let up = parent[parent[i as usize] as usize];
            parent[i as usize] = up;
            i = up;
        }
        i
    }
    for t in &surface.triangles {
        let r0 = find(&mut parent, t[0]);
        for &v in &t[1..] {
            let r = find(&mut parent, v);
            let r0 = find(&mut parent, r0);
            if r != r0 {
                parent[r.max(r0) as usize] = r.min(r0);
            }
        }
    }
    let mut volume: HashMap<u32, f64> = HashMap::new();
    let roots: Vec<u32> = surface
        .triangles
        .iter()
        .map(|t| find(&mut parent, t[0]))
        .collect();
    for (t, root) in surface.triangles.iter().zip(&roots) {
        let [a, b, c] = t.map(|i| surface.points[i as usize]);
        *volume.entry(*root).or_insert(0.0) += v3::dot(a, v3::cross(b, c)) / 6.0;
    }
    let small: Vec<u32> = volume
        .iter()
        .filter(|(_, v)| v.abs() < smallest)
        .map(|(r, _)| *r)
        .collect();
    if small.is_empty() {
        return;
    }
    let kept: Vec<[u32; 3]> = surface
        .triangles
        .iter()
        .zip(&roots)
        .filter(|(_, root)| !small.contains(root))
        .map(|(t, _)| *t)
        .collect();
    // The points still used, renumbered.
    let mut number = vec![u32::MAX; n];
    let mut points = Vec::new();
    let triangles = kept
        .iter()
        .map(|t| {
            t.map(|i| {
                if number[i as usize] == u32::MAX {
                    number[i as usize] = points.len() as u32;
                    points.push(surface.points[i as usize]);
                }
                number[i as usize]
            })
        })
        .collect();
    surface.dropped += small.len();
    surface.points = points;
    surface.triangles = triangles;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_of_voxels_becomes_a_closed_surface_of_its_volume() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: [20, 20, 20],
        };
        let radius = 7.0;
        let density: Vec<f64> = (0..grid.cell_count())
            .map(|cell| {
                let r = v3::distance(grid.cell_centre(grid.cell_coords(cell)), [10.0; 3]);
                if r < radius { 1.0 } else { 0.0 }
            })
            .collect();
        let surface = iso_surface(&grid, &density, 0.5, 10);
        assert!(surface.is_closed());
        let exact = 4.0 / 3.0 * std::f64::consts::PI * f64::powi(radius, 3);
        let volume = surface.volume();
        assert!(
            (volume - exact).abs() < 0.06 * exact,
            "{volume} against {exact}"
        );
        // One sphere: V − E + F = 2.
        let edges = surface.triangles.len() * 3 / 2;
        let euler = surface.points.len() as i64 - edges as i64 + surface.triangles.len() as i64;
        assert_eq!(euler, 2);
        // A speck of one voxel beside it is dropped.
        let mut speckled = density.clone();
        speckled[grid.cell_index([1, 1, 1])] = 1.0;
        let surface = iso_surface(&grid, &speckled, 0.5, 10);
        assert_eq!(surface.dropped, 1);
        assert!(surface.is_closed());
    }
}
