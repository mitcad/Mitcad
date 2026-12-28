// SPDX-License-Identifier: MIT
//! The structured voxel grid of a topology optimisation (mitcad#3281): its
//! placement over the design space (symmetric about the symmetry planes,
//! padded so that the multigrid can halve it) and the supports and loads
//! of the study's tet10 mesh carried onto the grid's nodes. The grid
//! itself and its cells inside a closed surface are `mitcad-voxel`'s
//! (mitcad#6076), under their names here as before.

use mitcad_vec3::Vec3;

use super::multigrid::halvings_to_factor;
use crate::error::FeaError;
use crate::mesh::{Mesh, TET10_FACES};

pub use mitcad_voxel::grid::{
    Surface, VoxelGrid, closest_on_triangle, inside, near_triangles, touched, trilinear,
};

/// What a voxel is in the optimisation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Kept empty: outside the design space, or in an obstacle.
    Void,
    /// The optimisation chooses its density.
    Design,
    /// Kept full: a preserved region.
    Solid,
}

/// A grid planned over a design space's box: the grid and, per axis, how
/// many times the multigrid halves it.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub grid: VoxelGrid,
    pub halvings: [usize; 3],
    /// Per axis, the cell index at which a symmetry plane lies (cells
    /// `i` and `2 m - 1 - i` mirror each other).
    pub mirror: [Option<usize>; 3],
}

/// The most times an axis is halved.
const MAX_HALVINGS: usize = 8;

/// The grid over the box `[low, high]` with voxels of side `size`, placed
/// so that each symmetry plane (`(axis, coordinate)`) lies on voxel faces
/// with as many voxels on each side, padded at the high end of each axis
/// so that the multigrid can halve it (at most an eighth more voxels).
pub fn plan(low: Vec3, high: Vec3, size: f64, symmetry: &[(usize, f64)]) -> Result<Plan, FeaError> {
    if !(size.is_finite() && size > 0.0) {
        return Err(FeaError::Setup(
            "the voxel size must be positive".to_owned(),
        ));
    }
    let mut origin = [0.0; 3];
    let mut cells = [0; 3];
    let mut halvings = [0; 3];
    let mut mirror = [None; 3];
    for d in 0..3 {
        let (lo, hi) = (low[d], high[d]);
        let raw = match symmetry.iter().find(|(axis, _)| *axis == d) {
            Some(&(_, at)) => {
                if !(at > lo && at < hi) {
                    return Err(FeaError::Setup(format!(
                        "the symmetry plane across {} does not cut the design space",
                        ["X", "Y", "Z"][d]
                    )));
                }
                let half = (at - lo).max(hi - at);
                let m = ((half / size) - 1e-9).ceil().max(1.0) as usize;
                origin[d] = at - m as f64 * size;
                mirror[d] = Some(m);
                2 * m
            }
            None => {
                let m = (((hi - lo) / size) - 1e-9).ceil().max(1.0) as usize;
                origin[d] = lo - (m as f64 * size - (hi - lo)) / 2.0;
                m
            }
        };
        let mut best = 0;
        for k in 1..=MAX_HALVINGS {
            let step = 1usize << k;
            let padded = raw.div_ceil(step) * step;
            if (padded - raw) as f64 <= raw as f64 / 8.0 {
                best = k;
            }
            if raw.div_ceil(step) <= 1 {
                break;
            }
        }
        let step = 1usize << best;
        cells[d] = raw.div_ceil(step) * step;
        halvings[d] = best;
    }
    Ok(Plan {
        grid: VoxelGrid {
            origin,
            size,
            cells,
        },
        halvings: halvings_to_factor(cells, halvings),
        mirror,
    })
}

/// The boundary triangles (corners only) of each body of a tet10 mesh,
/// facing out: the element faces no other element of the body shares.
pub fn body_surfaces(mesh: &Mesh, bodies: usize) -> Vec<Surface> {
    use std::collections::HashMap;
    let mut seen: HashMap<[usize; 3], (usize, [usize; 3], usize)> = HashMap::new();
    for element in &mesh.elements {
        for face in TET10_FACES {
            let corners = [
                element.nodes[face[0]],
                element.nodes[face[1]],
                element.nodes[face[2]],
            ];
            let mut key = corners;
            key.sort_unstable();
            seen.entry(key)
                .and_modify(|entry| entry.0 += 1)
                .or_insert((1, corners, element.body));
        }
    }
    let mut surfaces = vec![Surface::new(); bodies];
    let mut faces: Vec<_> = seen.into_values().filter(|e| e.0 == 1).collect();
    // A fixed order whatever the map's.
    faces.sort_unstable_by_key(|e| e.1);
    for (_, corners, body) in faces {
        if let Some(surface) = surfaces.get_mut(body) {
            surface.push(corners.map(|n| mesh.nodes[n]));
        }
    }
    surfaces
}

/// The voxel that is not void nearest to `point` (within two voxels of
/// the one holding it), by the distance from the point to the voxel.
pub fn nearest_material_cell(grid: &VoxelGrid, roles: &[Role], point: Vec3) -> Option<[usize; 3]> {
    let home = grid.cell_of(point);
    let mut best: Option<([usize; 3], f64)> = None;
    for reach in 1..=2isize {
        for dk in -reach..=reach {
            for dj in -reach..=reach {
                for di in -reach..=reach {
                    let ijk = [di, dj, dk];
                    let mut cell = [0usize; 3];
                    let mut inside = true;
                    for d in 0..3 {
                        let v = home[d] as isize + ijk[d];
                        if v < 0 || v >= grid.cells[d] as isize {
                            inside = false;
                            break;
                        }
                        cell[d] = v as usize;
                    }
                    if !inside || roles[grid.cell_index(cell)] == Role::Void {
                        continue;
                    }
                    // The distance from the point to the voxel's box.
                    let corner = grid.node_point(cell);
                    let mut squared = 0.0;
                    for d in 0..3 {
                        let below = corner[d] - point[d];
                        let above = point[d] - (corner[d] + grid.size);
                        let gap = below.max(above).max(0.0);
                        squared += gap * gap;
                    }
                    if best.is_none_or(|(_, b)| squared < b) {
                        best = Some((cell, squared));
                    }
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(cell, _)| cell)
}
