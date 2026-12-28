// SPDX-License-Identifier: MIT
//! A grid of cubes over closed triangle surfaces: which cells' centres lie
//! inside (ray casting: the winding number of the crossings along each
//! column of cells), which lie near a triangle, and the weights of a point
//! at a cell's corners.

use mitcad_vec3::{self as v3, Vec3};

/// The offset `(i, j, k)` of a cell's local corner `a = i + 2 j + 4 k`.
pub const fn corner(a: usize) -> [usize; 3] {
    [a & 1, (a >> 1) & 1, (a >> 2) & 1]
}

/// A voxel grid: cubes of side `size` from `origin`, `cells[d]` along axis
/// `d`. Cell `(i, j, k)` has index `i + nx (j + ny k)`, node `(i, j, k)`
/// index `i + (nx + 1) (j + (ny + 1) k)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoxelGrid {
    /// The lowest corner.
    pub origin: Vec3,
    /// The side of a voxel.
    pub size: f64,
    /// The voxels along X, Y and Z.
    pub cells: [usize; 3],
}

impl VoxelGrid {
    /// The number of voxels.
    pub fn cell_count(&self) -> usize {
        self.cells[0] * self.cells[1] * self.cells[2]
    }

    /// The nodes along each axis.
    pub fn node_dims(&self) -> [usize; 3] {
        self.cells.map(|c| c + 1)
    }

    /// The number of nodes.
    pub fn node_count(&self) -> usize {
        let [a, b, c] = self.node_dims();
        a * b * c
    }

    pub fn cell_index(&self, [i, j, k]: [usize; 3]) -> usize {
        i + self.cells[0] * (j + self.cells[1] * k)
    }

    pub fn cell_coords(&self, index: usize) -> [usize; 3] {
        let [nx, ny, _] = self.cells;
        [index % nx, (index / nx) % ny, index / (nx * ny)]
    }

    pub fn node_index(&self, [i, j, k]: [usize; 3]) -> usize {
        let [nx, ny, _] = self.node_dims();
        i + nx * (j + ny * k)
    }

    pub fn node_coords(&self, index: usize) -> [usize; 3] {
        let [nx, ny, _] = self.node_dims();
        [index % nx, (index / nx) % ny, index / (nx * ny)]
    }

    /// The centre of a voxel.
    pub fn cell_centre(&self, ijk: [usize; 3]) -> Vec3 {
        [0, 1, 2].map(|d| self.origin[d] + (ijk[d] as f64 + 0.5) * self.size)
    }

    /// A node's position.
    pub fn node_point(&self, ijk: [usize; 3]) -> Vec3 {
        [0, 1, 2].map(|d| self.origin[d] + ijk[d] as f64 * self.size)
    }

    /// A voxel's eight nodes by local corner ([`corner`]).
    pub fn cell_nodes(&self, [i, j, k]: [usize; 3]) -> [usize; 8] {
        std::array::from_fn(|a| {
            let [di, dj, dk] = corner(a);
            self.node_index([i + di, j + dj, k + dk])
        })
    }

    /// The voxel holding `point`, the nearest one when it lies outside.
    pub fn cell_of(&self, point: Vec3) -> [usize; 3] {
        [0, 1, 2].map(|d| {
            let t = ((point[d] - self.origin[d]) / self.size).floor();
            if t <= 0.0 {
                0
            } else {
                (t as usize).min(self.cells[d] - 1)
            }
        })
    }
}

/// A closed triangle surface, triangles counter-clockwise seen from
/// outside.
pub type Surface = Vec<[Vec3; 3]>;

/// The voxels whose centres lie inside the closed surface: along each
/// column of voxels (a ray along Z through the centres, nudged off the
/// triangles' edges), the winding number of the crossings below a centre.
pub fn inside(grid: &VoxelGrid, surface: &[[Vec3; 3]]) -> Vec<bool> {
    let [nx, ny, nz] = grid.cells;
    let h = grid.size;
    // A nudge that no edge of a tessellation lines up with.
    let nudge = [h * 1.234_567e-7, h * 0.765_432_1e-7];
    let mut columns: Vec<Vec<(f64, i32)>> = vec![Vec::new(); nx * ny];
    let column_of = |x: f64, origin: f64| (x - origin) / h - 0.5;
    for t in surface {
        let [a, b, c] = *t;
        let normal_z = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if normal_z == 0.0 || !normal_z.is_finite() {
            continue;
        }
        let normal = v3::cross(v3::sub(b, a), v3::sub(c, a));
        let lo = [0, 1].map(|d| a[d].min(b[d]).min(c[d]));
        let hi = [0, 1].map(|d| a[d].max(b[d]).max(c[d]));
        let range = |d: usize, count: usize| {
            // One column more on each side: the ray is nudged, so a corner
            // on a column's centre may leave it on the other side of the
            // triangle's bounds. Whether it crosses is decided below.
            let from = (column_of(lo[d], grid.origin[d]).ceil() - 1.0).max(0.0);
            let to = column_of(hi[d], grid.origin[d]).floor() + 1.0;
            if to < 0.0 || from > (count - 1) as f64 {
                return 0..0;
            }
            (from as usize)..((to as usize).min(count - 1) + 1)
        };
        let sign = if normal_z < 0.0 { 1 } else { -1 };
        for j in range(1, ny) {
            let y = grid.origin[1] + (j as f64 + 0.5) * h + nudge[1];
            for i in range(0, nx) {
                let x = grid.origin[0] + (i as f64 + 0.5) * h + nudge[0];
                let w0 = cross2(b, c, x, y);
                let w1 = cross2(c, a, x, y);
                let w2 = cross2(a, b, x, y);
                let inside = if normal_z > 0.0 {
                    w0 > 0.0 && w1 > 0.0 && w2 > 0.0
                } else {
                    w0 < 0.0 && w1 < 0.0 && w2 < 0.0
                };
                if !inside {
                    continue;
                }
                let z = a[2] - (normal[0] * (x - a[0]) + normal[1] * (y - a[1])) / normal[2];
                columns[i + nx * j].push((z, sign));
            }
        }
    }
    let mut inside = vec![false; grid.cell_count()];
    for j in 0..ny {
        for i in 0..nx {
            let column = &mut columns[i + nx * j];
            column.sort_unstable_by(|p, q| p.0.total_cmp(&q.0));
            let mut winding = 0;
            let mut next = 0;
            for k in 0..nz {
                let z = grid.origin[2] + (k as f64 + 0.5) * h;
                while next < column.len() && column[next].0 < z {
                    winding += column[next].1;
                    next += 1;
                }
                if winding > 0 {
                    inside[grid.cell_index([i, j, k])] = true;
                }
            }
        }
    }
    inside
}

/// `(q - p) × (point - p)`'s Z for the 2D point `(x, y)`.
fn cross2(p: Vec3, q: Vec3, x: f64, y: f64) -> f64 {
    (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
}

/// The point of triangle `abc` closest to `p` (Ericson, "Real-Time
/// Collision Detection", 5.1.5).
pub fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = v3::sub(b, a);
    let ac = v3::sub(c, a);
    let ap = v3::sub(p, a);
    let d1 = v3::dot(ab, ap);
    let d2 = v3::dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = v3::sub(p, b);
    let d3 = v3::dot(ab, bp);
    let d4 = v3::dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return v3::add_scaled(a, ab, v);
    }
    let cp = v3::sub(p, c);
    let d5 = v3::dot(ab, cp);
    let d6 = v3::dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return v3::add_scaled(a, ac, w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return v3::add_scaled(b, v3::sub(c, b), w);
    }
    let denominator = 1.0 / (va + vb + vc);
    let v = vb * denominator;
    let w = vc * denominator;
    v3::add(a, v3::add(v3::scale(ab, v), v3::scale(ac, w)))
}

/// Marks as `mark` the voxels for which `eligible` holds whose centres lie
/// within `distance` of a triangle.
pub fn near_triangles(
    grid: &VoxelGrid,
    triangles: &[[Vec3; 3]],
    distance: f64,
    eligible: &dyn Fn(usize) -> bool,
    marked: &mut [bool],
) {
    for t in triangles {
        let lo = [0, 1, 2].map(|d| t[0][d].min(t[1][d]).min(t[2][d]) - distance);
        let hi = [0, 1, 2].map(|d| t[0][d].max(t[1][d]).max(t[2][d]) + distance);
        let from = grid.cell_of(lo);
        let to = grid.cell_of(hi);
        for k in from[2]..=to[2] {
            for j in from[1]..=to[1] {
                for i in from[0]..=to[0] {
                    let cell = grid.cell_index([i, j, k]);
                    if marked[cell] || !eligible(cell) {
                        continue;
                    }
                    let centre = grid.cell_centre([i, j, k]);
                    let closest = closest_on_triangle(centre, t[0], t[1], t[2]);
                    if v3::distance(centre, closest) <= distance {
                        marked[cell] = true;
                    }
                }
            }
        }
    }
}

/// Marks the voxels a triangle passes through (separating axes:
/// Akenine-Moller, "Fast 3D Triangle-Box Overlap Testing", 2001), as far as
/// `eligible` holds. One that only lies on a voxel's face, to a millionth of
/// the voxel, does not pass through it.
pub fn touched(
    grid: &VoxelGrid,
    triangles: &[[Vec3; 3]],
    eligible: &dyn Fn(usize) -> bool,
    marked: &mut [bool],
) {
    let half = grid.size / 2.0 * (1.0 - 1e-6);
    let top = [0, 1, 2].map(|d| grid.origin[d] + grid.cells[d] as f64 * grid.size);
    for t in triangles {
        let lo = [0, 1, 2].map(|d| t[0][d].min(t[1][d]).min(t[2][d]));
        let hi = [0, 1, 2].map(|d| t[0][d].max(t[1][d]).max(t[2][d]));
        if (0..3).any(|d| hi[d] < grid.origin[d] || lo[d] > top[d]) {
            continue;
        }
        let sides = [
            v3::sub(t[1], t[0]),
            v3::sub(t[2], t[1]),
            v3::sub(t[0], t[2]),
        ];
        let mut axes = vec![v3::cross(sides[0], sides[1])];
        for side in sides {
            for d in 0..3 {
                let mut unit = [0.0; 3];
                unit[d] = 1.0;
                axes.push(v3::cross(unit, side));
            }
        }
        let from = grid.cell_of(lo);
        let to = grid.cell_of(hi);
        for k in from[2]..=to[2] {
            for j in from[1]..=to[1] {
                for i in from[0]..=to[0] {
                    let cell = grid.cell_index([i, j, k]);
                    if marked[cell] || !eligible(cell) {
                        continue;
                    }
                    let centre = grid.cell_centre([i, j, k]);
                    let p = t.map(|p| v3::sub(p, centre));
                    let apart = |axis: Vec3| {
                        let on = p.map(|p| v3::dot(p, axis));
                        let reach = half * axis.iter().map(|a| a.abs()).sum::<f64>();
                        on.iter().all(|v| *v > reach) || on.iter().all(|v| *v < -reach)
                    };
                    let beside =
                        (0..3).any(|d| lo[d] - centre[d] > half || hi[d] - centre[d] < -half);
                    if !beside && !axes.iter().any(|axis| apart(*axis)) {
                        marked[cell] = true;
                    }
                }
            }
        }
    }
}

/// The trilinear weights of `point` at the eight nodes of voxel `cell`
/// (the point clamped into the voxel). A point within a round-off of a
/// voxel face (a relative 1e-9 of the voxel) lies on it: its weights at
/// the far nodes are exactly zero, not a noise of 1e-17 (mitcad#3281).
pub fn trilinear(grid: &VoxelGrid, cell: [usize; 3], point: Vec3) -> [f64; 8] {
    const ON_FACE: f64 = 1e-9;
    let lowest = grid.node_point(cell);
    let t = [0, 1, 2].map(|d| {
        let t = ((point[d] - lowest[d]) / grid.size).clamp(0.0, 1.0);
        if t < ON_FACE {
            0.0
        } else if t > 1.0 - ON_FACE {
            1.0
        } else {
            t
        }
    });
    std::array::from_fn(|a| {
        let c = corner(a);
        (0..3)
            .map(|d| if c[d] == 1 { t[d] } else { 1.0 - t[d] })
            .product()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box from `low` to `high`, its triangles counter-clockwise seen
    /// from outside.
    fn block(low: Vec3, high: Vec3) -> Surface {
        let p = |a: usize| {
            let c = corner(a);
            [0, 1, 2].map(|d| if c[d] == 0 { low[d] } else { high[d] })
        };
        [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .iter()
        .flat_map(|[a, b, c, d]| [[p(*a), p(*b), p(*c)], [p(*a), p(*c), p(*d)]])
        .collect()
    }

    #[test]
    fn a_blocks_cells_are_those_with_their_centres_inside() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 0.5,
            cells: [10, 8, 6],
        };
        let (low, high) = ([1.0, 1.0, 1.0], [3.0, 2.0, 2.5]);
        let surface = block(low, high);
        let within = inside(&grid, &surface);
        assert_eq!(within.iter().filter(|v| **v).count(), 4 * 2 * 3);
        for (cell, &is_inside) in within.iter().enumerate() {
            let c = grid.cell_centre(grid.cell_coords(cell));
            let expected = (0..3).all(|d| c[d] > low[d] && c[d] < high[d]);
            assert_eq!(is_inside, expected, "voxel at {c:?}");
        }
        // Facing in, the same box holds nothing.
        let reversed: Surface = surface.iter().map(|t| [t[0], t[2], t[1]]).collect();
        assert!(inside(&grid, &reversed).iter().all(|v| !v));
    }

    /// A square bar of 0.4 voxels holds no centre, but passes through the
    /// four voxels along it wherever it lies, or through twice as many where
    /// it lies across their sides; one that ends on a voxel's face does not
    /// reach the voxel behind it.
    #[test]
    fn a_bar_thinner_than_a_voxel_touches_every_voxel_it_passes() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: [4, 4, 4],
        };
        for (at, count) in [(1.55, 4), (1.8, 8)] {
            let bar = block([at, 1.55, 0.0], [at + 0.4, 1.95, 4.0]);
            assert!(!inside(&grid, &bar).contains(&true));
            let mut marked = vec![false; grid.cell_count()];
            touched(&grid, &bar, &|_| true, &mut marked);
            assert_eq!(marked.iter().filter(|m| **m).count(), count, "at {at}");
        }
        let whole = block([1.0, 1.0, 1.0], [2.0, 2.0, 2.0]);
        let mut marked = vec![false; grid.cell_count()];
        touched(&grid, &whole, &|_| true, &mut marked);
        assert!(!marked.contains(&true));
        // A triangle beside a voxel's corner, whose bounds overlap it.
        let mut marked = vec![false; grid.cell_count()];
        let slanted = [[0.0, 2.1, 0.5], [2.1, 0.0, 0.5], [2.1, 0.0, 0.6]];
        touched(&grid, &[slanted], &|_| true, &mut marked);
        assert!(!marked[grid.cell_index([0, 0, 0])] && marked[grid.cell_index([1, 0, 0])]);
    }

    /// Two pyramids foot to foot whose tips stand over a column's centre to
    /// within rounding: the ray, nudged past them, still meets both.
    #[test]
    fn a_corner_over_a_columns_centre_loses_no_column() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: [9, 9, 9],
        };
        for off in [-1e-9, 0.0, 1e-9] {
            let at = |d: usize, by: f64| {
                let mut p = [4.5 + off, 4.5 + off, 4.5];
                p[d] += by;
                p
            };
            let r = 3.3;
            let mut surface = Vec::new();
            for (sx, sy, sz) in [
                (r, r, r),
                (-r, r, r),
                (-r, -r, r),
                (r, -r, r),
                (r, r, -r),
                (-r, r, -r),
                (-r, -r, -r),
                (r, -r, -r),
            ] {
                let mut t = [at(0, sx), at(1, sy), at(2, sz)];
                if sx * sy * sz < 0.0 {
                    t.swap(1, 2);
                }
                surface.push(t);
            }
            let inside = inside(&grid, &surface);
            for (index, inside) in inside.iter().enumerate() {
                let far: i64 = grid
                    .cell_coords(index)
                    .iter()
                    .map(|&c| (c as i64 - 4).abs())
                    .sum();
                assert_eq!(*inside, far <= 3, "{off}: {:?}", grid.cell_coords(index));
            }
        }
    }

    #[test]
    fn the_weights_of_a_point_find_the_point() {
        let grid = VoxelGrid {
            origin: [1.0, 2.0, 3.0],
            size: 2.0,
            cells: [2, 2, 2],
        };
        let point = [1.5, 5.0, 4.2];
        let cell = grid.cell_of(point);
        let weights = trilinear(&grid, cell, point);
        for (d, wanted) in point.iter().enumerate() {
            let at: f64 = (0..8)
                .map(|a| weights[a] * grid.node_point([0, 1, 2].map(|e| cell[e] + corner(a)[e]))[d])
                .sum();
            assert!((at - wanted).abs() < 1e-12);
        }
    }
}
