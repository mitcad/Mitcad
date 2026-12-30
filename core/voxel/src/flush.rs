// SPDX-License-Identifier: MIT
//! The iso-surface of a shape within a space, flush with the space's faces
//! (mitcad#7197), for [`super::iso::iso_surface_within`].
//!
//! Closed by a layer of empty voxels round it, a surface is pulled inwards at a
//! face of the space by the more the less dense the voxel there is. And as the
//! tetrahedra's diagonals all run one way, a member's edge along such a face
//! comes out sharp on one of its sides and bevelled in teeth on the other. The
//! smoothing then makes waves of the teeth, a voxel long and a twentieth of one
//! deep, which give a member two voxels thick half as much stress again.
//!
//! So only the space itself is cut, and its faces close the surface:
//!
//! - **The lattice** is that of half voxels: the voxels' centres, faces, edges and
//!   corners. A value there is the mean of the space's voxels that meet in it, so
//!   the shape reaches a face as wide as it is beside it.
//! - **The cut:** each of a voxel's eight octants in the six tetrahedra round its
//!   diagonal (as in [`super::iso`]), and the triangles of those that lie on a face
//!   of the space, cut at the same points.
//! - **Closed:** where the voxels of the space, or those beside it, meet in an edge
//!   or a corner only, its two sides would share the surface's edge. There the
//!   value is 0, and the surface passes by.
//! - **The faces' names:** a triangle on a flat face of the space says which way the
//!   face looks, so that the smoothing keeps it there with a sharp edge. Smoothed
//!   with the sides beside it, a member's edge got waves that gave it up to twice its
//!   stress. The steps of a face that slants through the voxels are not flat
//!   ([`Cut::flat`]): they are to be smoothed away.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::grid::VoxelGrid;
use crate::iso::TETS;

/// How far from either end of an edge the surface passes it at least, as a share
/// of the edge: a hundredth of a voxel, so that no two points are one.
const OFF_THE_ENDS: f64 = 0.02;

/// A face of the space that goes on for this many voxels is flat, also when a step
/// begins at its end.
const LONG: usize = 8;

/// What a triangle has for a name that is on no flat face of the space.
pub(crate) const NO_FACE: u8 = 0;

/// The surface round a shape within a space.
pub(crate) struct Within {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Each triangle's name: [`NO_FACE`], or for a flat face of the space `1 + 2 d`,
    /// `d` the axis it is across, and one more when it looks up the axis.
    pub faces: Vec<u8>,
}

/// The closed surface round where the voxels' `density` within `space` is above
/// `threshold` (above 0).
pub(crate) fn cut(grid: &VoxelGrid, density: &[f64], threshold: f64, space: &[bool]) -> Within {
    let mut cut = Cut::new(grid, density, threshold, space);
    for cell in (0..grid.cell_count()).filter(|cell| space[*cell]) {
        for octant in 0..8 {
            cut.octant(grid.cell_coords(cell), octant, space);
        }
    }
    Within {
        points: cut.points,
        triangles: cut.triangles,
        faces: cut.faces,
    }
}

/// How full each voxel is of the shape whose surface [`cut`] gives, from 0 to 1.
pub(crate) fn fills(grid: &VoxelGrid, density: &[f64], threshold: f64, space: &[bool]) -> Vec<f64> {
    let cut = Cut::new(grid, density, threshold, space);
    (0..grid.cell_count())
        .map(|cell| {
            if !space[cell] {
                return 0.0;
            }
            let at = grid.cell_coords(cell);
            let inside: f64 = (0..8)
                .flat_map(|octant| {
                    let nodes = cut.corners(at, octant);
                    TETS.map(|tet| cut.share_inside(tet.map(|corner| nodes[corner])))
                })
                .sum();
            inside / (8 * TETS.len()) as f64
        })
        .collect()
}

struct Cut<'a> {
    grid: &'a VoxelGrid,
    threshold: f64,
    /// The nodes of the lattice of half voxels along each axis.
    dims: [usize; 3],
    values: Vec<f64>,
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    faces: Vec<u8>,
    /// The point on each edge that has one, by its two nodes; at a node by that
    /// node twice.
    numbers: HashMap<(usize, usize), u32>,
}

impl<'a> Cut<'a> {
    fn new(grid: &'a VoxelGrid, density: &[f64], threshold: f64, space: &[bool]) -> Self {
        let mut cut = Self {
            grid,
            threshold,
            dims: grid.cells.map(|n| 2 * n + 1),
            values: Vec::new(),
            points: Vec::new(),
            triangles: Vec::new(),
            faces: Vec::new(),
            numbers: HashMap::new(),
        };
        let nodes: usize = cut.dims.iter().product();
        cut.values = (0..nodes)
            .map(|node| cut.value(node, density, space))
            .collect();
        cut
    }

    fn node(&self, at: [usize; 3]) -> usize {
        at[0] + self.dims[0] * (at[1] + self.dims[1] * at[2])
    }

    fn coords(&self, node: usize) -> [usize; 3] {
        let [nx, ny, _] = self.dims;
        [node % nx, (node / nx) % ny, node / (nx * ny)]
    }

    fn place(&self, node: usize) -> Vec3 {
        let at = self.coords(node);
        std::array::from_fn(|d| self.grid.origin[d] + 0.5 * at[d] as f64 * self.grid.size)
    }

    fn inside(&self, node: usize) -> bool {
        self.values[node] > self.threshold
    }

    /// The mean density of the voxels of the space that meet in a node; 0 where
    /// none does, and where they or those beside them meet in an edge or a corner
    /// only.
    fn value(&self, node: usize, density: &[f64], space: &[bool]) -> f64 {
        let at = self.coords(node);
        let (mut sum, mut count) = (0.0, 0.0);
        let (mut within, mut beside) = (0u8, 0u8);
        for corner in 0..8usize {
            let up: [usize; 3] = std::array::from_fn(|d| (corner >> d) & 1);
            // Halfway through a voxel both sides along an axis are that voxel.
            if (0..3).any(|d| at[d] % 2 == 1 && up[d] == 1) {
                continue;
            }
            // One more than the voxel's number, for those below the first.
            let next: [usize; 3] = std::array::from_fn(|d| at[d].div_ceil(2) + up[d]);
            let cell = (0..3)
                .all(|d| (1..=self.grid.cells[d]).contains(&next[d]))
                .then(|| self.grid.cell_index(next.map(|n| n - 1)))
                .filter(|cell| space[*cell]);
            match cell {
                Some(cell) => {
                    sum += density[cell];
                    count += 1.0;
                    within |= 1 << corner;
                }
                None => beside |= 1 << corner,
            }
        }
        if count > 0.0 && hang_together(within) && hang_together(beside) {
            sum / count
        } else {
            0.0
        }
    }

    /// The nodes of the octant of the voxel at `cell` on the side of its corner
    /// `octant`.
    fn corners(&self, cell: [usize; 3], octant: usize) -> [usize; 8] {
        std::array::from_fn(|corner| {
            self.node(std::array::from_fn(|d| {
                2 * cell[d] + ((octant >> d) & 1) + ((corner >> d) & 1)
            }))
        })
    }

    /// The share of a tetrahedron's volume that is inside, its values linear.
    fn share_inside(&self, nodes: [usize; 4]) -> f64 {
        let (inside, outside): (Vec<f64>, Vec<f64>) = nodes
            .into_iter()
            .map(|node| self.values[node] - self.threshold)
            .partition(|over| *over > 0.0);
        // The part of the edge from an inside node to an outside one.
        let part = |from: f64, to: f64| from / (from - to);
        match (inside.as_slice(), outside.as_slice()) {
            (_, []) => 1.0,
            ([], _) => 0.0,
            (&[a], others) => others.iter().map(|other| part(a, *other)).product(),
            (others, &[a]) => {
                let empty: f64 = others.iter().map(|other| 1.0 - part(*other, a)).product();
                1.0 - empty
            }
            (&[a, b], &[c, d]) => {
                let (ac, ad, bc, bd) = (part(a, c), part(a, d), part(b, c), part(b, d));
                ac * ad + ac * (1.0 - ad) * bd + (1.0 - ac) * bd * bc
            }
            _ => 0.0,
        }
    }

    /// Cuts the octant of the voxel at `cell` on the side of its corner `octant`.
    fn octant(&mut self, cell: [usize; 3], octant: usize, space: &[bool]) {
        let half: [usize; 3] = std::array::from_fn(|d| (octant >> d) & 1);
        let nodes = self.corners(cell, octant);
        let inside = nodes.map(|node| self.inside(node));
        if !inside.contains(&true) {
            return;
        }
        // The axes along which the next voxel is none of the space's.
        let ends: [bool; 3] = std::array::from_fn(|d| {
            let mut next = cell;
            if half[d] == 1 {
                next[d] += 1;
            } else if next[d] == 0 {
                return true;
            } else {
                next[d] -= 1;
            }
            next[d] >= self.grid.cells[d] || !space[self.grid.cell_index(next)]
        });
        if !inside.contains(&false) && !ends.contains(&true) {
            return;
        }
        let names: [u8; 3] = std::array::from_fn(|d| {
            if ends[d] && self.flat(cell, d, half[d] == 1, space) {
                1 + 2 * d as u8 + half[d] as u8
            } else {
                NO_FACE
            }
        });
        for tet in TETS {
            self.tetrahedron(tet.map(|corner| nodes[corner]));
            for d in (0..3).filter(|d| ends[*d]) {
                let on_face: Vec<usize> = tet
                    .into_iter()
                    .filter(|corner| (corner >> d) & 1 == half[d])
                    .map(|corner| nodes[corner])
                    .collect();
                if let Ok(face) = <[usize; 3]>::try_from(on_face) {
                    let mut outward = [0.0; 3];
                    outward[d] = if half[d] == 1 { 1.0 } else { -1.0 };
                    self.face(face, outward, names[d]);
                }
            }
        }
    }

    /// Whether the space's face across the axis `across`, on the upper or the lower
    /// side of the voxel at `cell`, is flat there: along both other axes it goes on for
    /// [`LONG`] voxels, or as far as the space itself does. Else a step up or down of a
    /// voxel or two begins at its end, as where a slanted face goes through the voxels.
    fn flat(&self, cell: [usize; 3], across: usize, upper: bool, space: &[bool]) -> bool {
        let cells = self.grid.cells;
        let has = |at: Option<[usize; 3]>| {
            at.is_some_and(|at| (0..3).all(|d| at[d] < cells[d]) && space[self.grid.cell_index(at)])
        };
        let step = |mut at: [usize; 3], d: usize, up: bool| {
            at[d] = if up { at[d] + 1 } else { at[d].checked_sub(1)? };
            Some(at)
        };
        (0..3).filter(|along| *along != across).all(|along| {
            let (mut long, mut stepped) = (1, false);
            for up in [false, true] {
                let mut at = cell;
                for _ in 0..LONG {
                    let Some(next) = step(at, along, up) else {
                        break;
                    };
                    if has(step(next, across, upper)) {
                        stepped = true;
                        break;
                    }
                    if !has(Some(next)) {
                        let down = step(next, across, !upper);
                        let further = down.and_then(|down| step(down, across, !upper));
                        stepped |= has(down) || has(further);
                        break;
                    }
                    long += 1;
                    at = next;
                }
            }
            !stepped || long >= LONG
        })
    }

    /// The surface through a tetrahedron.
    fn tetrahedron(&mut self, nodes: [usize; 4]) {
        let (inside, outside): (Vec<usize>, Vec<usize>) =
            nodes.into_iter().partition(|node| self.inside(*node));
        if inside.is_empty() || outside.is_empty() {
            return;
        }
        let outward = v3::sub(self.middle(&outside), self.middle(&inside));
        match (inside.as_slice(), outside.as_slice()) {
            (&[a], &[b, c, d]) | (&[b, c, d], &[a]) => {
                let corners = [b, c, d].map(|other| self.point(a, other));
                self.triangle(corners, outward, NO_FACE);
            }
            (&[a, b], &[c, d]) => {
                let [ac, ad, bd, bc] =
                    [(a, c), (a, d), (b, d), (b, c)].map(|(from, to)| self.point(from, to));
                self.triangle([ac, ad, bd], outward, NO_FACE);
                self.triangle([ac, bd, bc], outward, NO_FACE);
            }
            _ => {}
        }
    }

    /// The part of a triangle on the space's face `name` that is inside.
    fn face(&mut self, nodes: [usize; 3], outward: Vec3, name: u8) {
        let (inside, outside): (Vec<usize>, Vec<usize>) =
            nodes.into_iter().partition(|node| self.inside(*node));
        match (inside.as_slice(), outside.as_slice()) {
            (&[a, b, c], []) => {
                let corners = [a, b, c].map(|node| self.point(node, node));
                self.triangle(corners, outward, name);
            }
            (&[a, b], &[c]) => {
                let [at_a, at_b, bc, ac] =
                    [(a, a), (b, b), (b, c), (a, c)].map(|(from, to)| self.point(from, to));
                self.triangle([at_a, at_b, bc], outward, name);
                self.triangle([at_a, bc, ac], outward, name);
            }
            (&[a], &[b, c]) => {
                let corners = [a, b, c].map(|node| self.point(a, node));
                self.triangle(corners, outward, name);
            }
            _ => {}
        }
    }

    fn middle(&self, nodes: &[usize]) -> Vec3 {
        let sum = nodes
            .iter()
            .fold([0.0; 3], |sum, node| v3::add(sum, self.place(*node)));
        v3::scale(sum, 1.0 / nodes.len() as f64)
    }

    /// The number of the point where the surface passes the edge between two
    /// nodes, one inside and the other outside; of a node by itself.
    fn point(&mut self, one: usize, other: usize) -> u32 {
        let key = (one.min(other), one.max(other));
        if let Some(number) = self.numbers.get(&key) {
            return *number;
        }
        let (from, to) = (self.place(key.0), self.place(key.1));
        let share = if one == other {
            0.0
        } else {
            let (first, last) = (self.values[key.0], self.values[key.1]);
            ((first - self.threshold) / (first - last)).clamp(OFF_THE_ENDS, 1.0 - OFF_THE_ENDS)
        };
        let number = self.points.len() as u32;
        self.points
            .push(v3::add_scaled(from, v3::sub(to, from), share));
        self.numbers.insert(key, number);
        number
    }

    /// A triangle, counter-clockwise seen from where `outward` points.
    fn triangle(&mut self, mut corners: [u32; 3], outward: Vec3, name: u8) {
        let [p, q, r] = corners.map(|i| self.points[i as usize]);
        if v3::dot(v3::cross(v3::sub(q, p), v3::sub(r, p)), outward) < 0.0 {
            corners.swap(1, 2);
        }
        self.triangles.push(corners);
        self.faces.push(name);
    }
}

/// Whether the cubes round a point, by their corners' bits, all hang together by
/// their faces.
fn hang_together(cubes: u8) -> bool {
    let mut seen = cubes & cubes.wrapping_neg();
    loop {
        let along_x = ((seen & 0x55) << 1) | ((seen >> 1) & 0x55);
        let along_y = ((seen & 0x33) << 2) | ((seen >> 2) & 0x33);
        let along_z = ((seen & 0x0f) << 4) | (seen >> 4);
        let next = cubes & (seen | along_x | along_y | along_z);
        if next == seen {
            return seen == cubes;
        }
        seen = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voxel_is_as_full_as_the_cut_fills_it() {
        let grid = |cells: [usize; 3]| VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells,
        };
        // Between the second voxel and the third the value falls to 0.625 at their
        // common face and to 0.25 at the third's centre: ½ a third of the way.
        let row = fills(&grid([4, 1, 1]), &[1.0, 1.0, 0.25, 0.0], 0.5, &[true; 4]);
        for (found, expected) in row.iter().zip([1.0, 1.0, 1.0 / 6.0, 0.0]) {
            assert!((found - expected).abs() < 1e-12, "{row:?}");
        }
        // Whatever the densities, all of them together the volume of the cut,
        // whose points keep off the lattice's nodes by a little.
        let grid = grid([5, 4, 3]);
        let space = vec![true; grid.cell_count()];
        for seed in 1..8 {
            let density: Vec<f64> = (0..grid.cell_count())
                .map(|cell| (cell as f64 * 0.618_034 * f64::from(seed)).fract())
                .collect();
            let surface = cut(&grid, &density, 0.4, &space);
            let volume: f64 = surface
                .triangles
                .iter()
                .map(|triangle| {
                    let [a, b, c] = triangle.map(|i| surface.points[i as usize]);
                    v3::dot(a, v3::cross(b, c)) / 6.0
                })
                .sum();
            let full: f64 = fills(&grid, &density, 0.4, &space).iter().sum();
            assert!(
                volume > 1.0 && (full - volume).abs() < 0.01 * volume,
                "{full} {volume}"
            );
        }
    }

    #[test]
    fn the_steps_of_a_slanted_face_are_not_flat() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: [12, 12, 2],
        };
        // Two voxels along for one up; and with one step in the middle.
        for (steps, most) in [(2, 0), (6, 0), (10, 10)] {
            let space: Vec<bool> = (0..grid.cell_count())
                .map(|cell| {
                    let [i, j, _] = grid.cell_coords(cell);
                    j <= 3 + i / steps
                })
                .collect();
            let surface = cut(&grid, &vec![1.0; space.len()], 0.5, &space);
            let area = |name: u8| -> f64 {
                let faces = surface.faces.iter().zip(&surface.triangles);
                faces
                    .filter(|(face, _)| **face == name)
                    .map(|(_, triangle)| {
                        let [a, b, c] = triangle.map(|i| surface.points[i as usize]);
                        0.5 * v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)))
                    })
                    .sum()
            };
            // The two sides across Z whole; of the stepped side the long part.
            let voxels = space.iter().filter(|inside| **inside).count() as f64;
            assert!((area(5) - 0.5 * voxels).abs() < 1e-9);
            assert!((area(6) - 0.5 * voxels).abs() < 1e-9);
            let up = area(4);
            assert!((up - 2.0 * f64::from(most)).abs() < 1e-9, "{steps}: {up}");
            // Its other side goes from end to end.
            assert!((area(3) - 24.0).abs() < 1e-9);
        }
    }

    #[test]
    fn cubes_hang_together_by_their_faces() {
        for (cubes, together) in [
            (0, true),
            (0b0000_0001, true),
            (0b0000_0011, true),
            // Across an edge, and across the corner.
            (0b0000_1001, false),
            (0b1000_0001, false),
            // Round the edge.
            (0b0000_1011, true),
            (0b1111_1111, true),
        ] {
            assert_eq!(hang_together(cubes), together, "{cubes:08b}");
        }
    }
}
