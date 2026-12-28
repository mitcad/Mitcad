// SPDX-License-Identifier: MIT
//! Closed triangle surfaces in a grid of cells: the cells inside them, and
//! where the links between cells cross them.
//!
//! A link is cut where it crosses a triangle, whether or not the cell at
//! its other end lies inside: a plate thinner than a cell still stops the
//! flow on both of its sides. Cells that the flow around the bodies cannot
//! reach (a hollow body's inside) count as inside.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};
use mitcad_voxel::VoxelGrid;
use mitcad_voxel::grid::inside;

use crate::lattice::{Q, direction, index_of, opposite};
use crate::tank::{Cuts, OPEN};

/// How far outside a triangle, as a share of it, a crossing still counts,
/// so that none slips between two triangles.
const EDGE: f64 = 1e-6;

/// A cell whose middle lies this near a wall (as a share of the link) lies on
/// it. A crossing this far past either end of a link still counts: a face on
/// the cells' middles is met at 1 + 1e-16 as often as at 1.
const ON: f32 = 1e-6;
/// The triangles crossed between two looks at the stop flag
/// ([`cuts_until`]).
const TRIANGLES_PER_LOOK: usize = 4096;
/// The cells gone through between two looks at it.
const CELLS_PER_LOOK: usize = 1 << 18;

/// The bodies' cells and cut links in a grid.
pub fn cuts(grid: &VoxelGrid, bodies: &[Vec<[Vec3; 3]>]) -> Cuts {
    cuts_until(grid, bodies, &|| false)
}

/// [`cuts`] that gives up soon after `stop` says so (mitcad#6426): it looks
/// between the bodies, every few thousand triangles and while it goes
/// through the cells, and then gives what it has, which the caller throws
/// away.
pub fn cuts_until(grid: &VoxelGrid, bodies: &[Vec<[Vec3; 3]>], stop: &dyn Fn() -> bool) -> Cuts {
    let (owners, mut links, whole) = cells_of_until(grid, bodies, stop);
    let mut solid: Vec<bool> = owners.into_iter().map(|owner| owner > 0).collect();
    if !whole {
        return Cuts { solid, links };
    }
    for cell in shut_in(&links) {
        solid[cell] = true;
    }
    if stop() || !enclose(grid, &mut solid, &links, stop) {
        return Cuts { solid, links };
    }
    mend(grid, &solid, &mut links, stop);
    links.retain(|cell, _| !solid[*cell]);
    Cuts { solid, links }
}

/// The links bodies cut, by cell ([`Cuts::links`]), of the cells inside them too.
pub(crate) type Links = HashMap<usize, [f32; Q]>;

/// Which body each cell's middle lies in, counted from 1 (0: none; the first
/// of several), and the links their surfaces cut; not all of them once `stop`
/// says so.
pub(crate) fn cells_of(
    grid: &VoxelGrid,
    bodies: &[Vec<[Vec3; 3]>],
    stop: &dyn Fn() -> bool,
) -> (Vec<u32>, Links) {
    let (owners, links, _) = cells_of_until(grid, bodies, stop);
    (owners, links)
}

/// [`cells_of`] that looks at `stop` between the bodies and every few thousand
/// triangles (mitcad#6426); false when it said so, with what there is so far.
fn cells_of_until(
    grid: &VoxelGrid,
    bodies: &[Vec<[Vec3; 3]>],
    stop: &dyn Fn() -> bool,
) -> (Vec<u32>, Links, bool) {
    let mut owners = vec![0u32; grid.cell_count()];
    let mut links = Links::new();
    let high = [0, 1, 2].map(|d| grid.origin[d] + grid.cells[d] as f64 * grid.size);
    for (index, body) in bodies.iter().enumerate() {
        let near = body.iter().any(|t| {
            t.iter()
                .any(|p| (0..3).all(|d| p[d] >= grid.origin[d] && p[d] <= high[d]))
        });
        let around = {
            let (low, top) = extent(body.iter().flatten().copied());
            (0..3).all(|d| low[d] <= high[d] && top[d] >= grid.origin[d])
        };
        if !near && !around {
            continue;
        }
        if stop() {
            return (owners, links, false);
        }
        for (owner, within) in owners.iter_mut().zip(inside(grid, body)) {
            if within && *owner == 0 {
                *owner = index as u32 + 1;
            }
        }
        for (k, triangle) in body.iter().enumerate() {
            if k.is_multiple_of(TRIANGLES_PER_LOOK) && stop() {
                return (owners, links, false);
            }
            cross(grid, triangle, &mut links);
        }
    }
    (owners, links, true)
}

/// The cells on a face, which count as body. As air such a cell would be shut
/// in between two walls at no distance: it keeps its first speed for ever,
/// turned round each step, and gives the face a force that is not there.
pub(crate) fn shut_in(links: &Links) -> Vec<usize> {
    links
        .iter()
        .filter(|(_, q)| {
            let on = |i: usize| (0.0..ON).contains(&q[i]);
            (0..Q / 2).any(|i| on(i) && on(opposite(i)))
        })
        .map(|(cell, _)| *cell)
        .collect()
}

/// Cuts the links into a body whose crossing was missed by rounding; not all
/// of them once `stop` says so.
pub(crate) fn mend(grid: &VoxelGrid, solid: &[bool], links: &mut Links, stop: &dyn Fn() -> bool) {
    let [nx, ny, nz] = grid.cells;
    for (cell, body) in solid.iter().enumerate() {
        if cell.is_multiple_of(CELLS_PER_LOOK) && stop() {
            return;
        }
        if !body {
            continue;
        }
        let here = grid.cell_coords(cell);
        for i in (0..Q).filter(|i| *i != 13) {
            let c = direction(i);
            let there = [0, 1, 2].map(|d| here[d] as i64 + i64::from(c[d]));
            if (0..3).any(|d| there[d] < 0 || there[d] >= [nx, ny, nz][d] as i64) {
                continue;
            }
            let other = grid.cell_index(there.map(|v| v as usize));
            if solid[other] {
                continue;
            }
            let q = &mut links.entry(other).or_insert([OPEN; Q])[opposite(i)];
            if *q < 0.0 {
                *q = 0.5;
            }
        }
    }
}

/// The box around points.
pub fn extent(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(low, high), p| {
            (
                [0, 1, 2].map(|d| low[d].min(p[d])),
                [0, 1, 2].map(|d| high[d].max(p[d])),
            )
        },
    )
}

/// The links a triangle cuts, the nearest crossing of each kept.
fn cross(grid: &VoxelGrid, [a, b, c]: &[Vec3; 3], links: &mut HashMap<usize, [f32; Q]>) {
    let h = grid.size;
    let (ab, ac) = (v3::sub(*b, *a), v3::sub(*c, *a));
    let normal = v3::cross(ab, ac);
    let area = v3::norm(normal);
    if !(area.is_finite() && area > 0.0) {
        return;
    }
    let normal = v3::scale(normal, 1.0 / area);
    let (low, high) = extent([*a, *b, *c].into_iter());
    // As far as a link still counts ([`ON`]): the cells a whole link away
    // from a face on the cells' middles were left out by rounding.
    let far = h * (1.0 + f64::from(ON));
    let range = |d: usize| {
        let from = ((low[d] - far - grid.origin[d]) / h - 0.5).ceil().max(0.0);
        let to = ((high[d] + far - grid.origin[d]) / h - 0.5).floor();
        if to < 0.0 {
            return 0..0;
        }
        (from as usize)..(to as usize + 1).min(grid.cells[d])
    };
    // The unit triangle's coordinates of a point of its plane.
    let (d00, d01, d11) = (v3::dot(ab, ab), v3::dot(ab, ac), v3::dot(ac, ac));
    let over = 1.0 / (d00 * d11 - d01 * d01);
    if !over.is_finite() {
        return;
    }
    let reach = 3f64.sqrt() * h;
    let slopes: [f64; Q] =
        std::array::from_fn(|i| h * v3::dot(normal, direction(i).map(f64::from)));
    for z in range(2) {
        for y in range(1) {
            for x in range(0) {
                let centre = grid.cell_centre([x, y, z]);
                let from = v3::sub(centre, *a);
                let distance = v3::dot(normal, from);
                if distance.abs() > reach {
                    continue;
                }
                for i in (0..Q).filter(|i| *i != 13) {
                    let t = -distance / slopes[i];
                    let on = f64::from(ON);
                    if !(-on..=1.0 + on).contains(&t) {
                        continue;
                    }
                    let t = t.clamp(0.0, 1.0);
                    let at = v3::add_scaled(from, direction(i).map(f64::from), t * h);
                    let (d20, d21) = (v3::dot(at, ab), v3::dot(at, ac));
                    let v = (d11 * d20 - d01 * d21) * over;
                    let w = (d00 * d21 - d01 * d20) * over;
                    if v < -EDGE || w < -EDGE || v + w > 1.0 + EDGE {
                        continue;
                    }
                    let q = &mut links.entry(grid.cell_index([x, y, z])).or_insert([OPEN; Q])[i];
                    if *q < 0.0 || (t as f32) < *q {
                        *q = t as f32;
                    }
                }
            }
        }
    }
}

/// Marks as inside what the flow cannot reach from the grid's sides; false,
/// with nothing marked, when `stop` said so first.
fn enclose(
    grid: &VoxelGrid,
    solid: &mut [bool],
    links: &HashMap<usize, [f32; Q]>,
    stop: &dyn Fn() -> bool,
) -> bool {
    let [nx, ny, nz] = grid.cells;
    let mut reached = vec![false; solid.len()];
    let mut open = Vec::new();
    for (cell, body) in solid.iter().enumerate() {
        let [x, y, z] = grid.cell_coords(cell);
        let side = x == 0 || y == 0 || z == 0 || x + 1 == nx || y + 1 == ny || z + 1 == nz;
        if side && !body {
            reached[cell] = true;
            open.push(cell);
        }
    }
    let faces = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ];
    let mut reached_count = 0usize;
    while let Some(cell) = open.pop() {
        reached_count += 1;
        if reached_count.is_multiple_of(CELLS_PER_LOOK) && stop() {
            return false;
        }
        let here = grid.cell_coords(cell);
        let cut = links.get(&cell);
        for c in faces {
            let there = [0, 1, 2].map(|d| here[d] as i64 + i64::from(c[d]));
            if (0..3).any(|d| there[d] < 0 || there[d] >= grid.cells[d] as i64)
                || cut.is_some_and(|q| q[index_of(c)] >= 0.0)
            {
                continue;
            }
            let other = grid.cell_index(there.map(|v| v as usize));
            if !solid[other] && !reached[other] {
                reached[other] = true;
                open.push(other);
            }
        }
    }
    for (cell, reached) in solid.iter_mut().zip(reached) {
        *cell |= !reached;
    }
    true
}
