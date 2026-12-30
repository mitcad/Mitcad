// SPDX-License-Identifier: MIT
//! Voxels' values evened out along a shape's slender members (mitcad#7197), for the
//! lightest shape.
//!
//! A slanted bar made of whole voxels is not straight: its middle lies up to a
//! seventh of a voxel beside its line, now on one side and now on the other. One
//! two voxels thick has then up to half as much stress again as a straight one,
//! elsewhere in each body, and it grows at each such place in turn. So the voxels'
//! values are averaged along the member they lie in, which makes it straight and
//! even without making it thicker or thinner.
//!
//! - **Which way a member runs:** the way its densities change the least, by the
//!   structure tensor `Σ w ∇ρ ∇ρᵀ` of the filtered densities within twice the
//!   filter's radius (J. Weickert, "Coherence-enhancing diffusion filtering", Int. J.
//!   Comput. Vis. 31, 1999, enhances lines in pictures by it). A wall has two such
//!   ways and so does a member as deep as its design space; a bar has one.
//! - **How far:** the mean's weights are Gaussian with [`ALONG`] along each of the
//!   two ways, the less the more the densities change along it too ([`CLEAR`]): at a
//!   joint, a corner or a small hole hardly at all, and across a member not.
//! - **The design's voxels only:** neither the kept ones nor those beside the design
//!   space say anything of a member that ends at them, and the design space's faces
//!   are no surface of it.

use mitcad_vec3::{self as v3, Vec3};

use super::grid::{Role, VoxelGrid};
use super::growth::{offset_from, within};
use crate::tensor::SymTensor;

/// The mean's standard deviation along a member, in voxels, and how many of them
/// far it goes.
const ALONG: f64 = 3.0;
const AS_FAR: f64 = 2.0;
/// The reach along a way is the share `((a - b) / (a + b))` to this power, `a` how
/// much the densities change the way they change the most and `b` along it: a bar
/// twice as wide as thick keeps its edges, and a crooked one is still seen as a bar.
const CLEAR: i32 = 3;
/// A way with less than this share of the whole reach is none.
const NO_WAY: f64 = 0.05;

/// The ways a design's members run.
pub struct Slender<'a> {
    grid: &'a VoxelGrid,
    design: Vec<bool>,
    /// The two ways along which the densities round a voxel change the least, each as
    /// long as the share of the whole reach that is taken; none where they do not
    /// change at all.
    ways: Vec<Option<[Vec3; 2]>>,
}

impl<'a> Slender<'a> {
    /// For the filtered densities `filtered` and a filter of `radius` voxels.
    pub fn new(grid: &'a VoxelGrid, roles: &[Role], filtered: &[f64], radius: f64) -> Self {
        let design: Vec<bool> = roles.iter().map(|role| *role == Role::Design).collect();
        let rises: Vec<Vec3> = (0..filtered.len())
            .map(|cell| {
                if !design[cell] {
                    return [0.0; 3];
                }
                let at = grid.cell_coords(cell);
                std::array::from_fn(|d| {
                    let beside = |step: isize| {
                        let mut offset = [0; 3];
                        offset[d] = step;
                        let other = offset_from(grid, at, offset).filter(|other| design[*other]);
                        filtered[other.unwrap_or(cell)]
                    };
                    0.5 * (beside(1) - beside(-1))
                })
            })
            .collect();
        let offsets = within(2.0 * radius);
        let ways = (0..filtered.len())
            .map(|cell| {
                if !design[cell] {
                    return None;
                }
                let at = grid.cell_coords(cell);
                let mut tensor = SymTensor::default();
                for (offset, weight) in &offsets {
                    if let Some(other) = offset_from(grid, at, *offset) {
                        let [x, y, z] = rises[other];
                        let square = SymTensor([x * x, y * y, z * z, x * y, y * z, z * x]);
                        tensor.add_scaled(&square, *weight);
                    }
                }
                if tensor.trace() <= 1e-9 {
                    return None;
                }
                let [(most, _), second, least] = tensor.principal_directions();
                Some([second, least].map(|(value, way)| {
                    let value = value.max(0.0);
                    let clear = ((most - value) / (most + value)).clamp(0.0, 1.0);
                    v3::scale(way, clear.powi(CLEAR))
                }))
            })
            .collect();
        Self { grid, design, ways }
    }

    /// Each value's mean with those along the member it lies in; none where there
    /// was none, and those outside the design as they were.
    pub fn evened(&self, values: &[Option<f64>]) -> Vec<Option<f64>> {
        let steps = (AS_FAR * ALONG).round() as isize;
        let weigh = |step: isize| (-0.5 * (step as f64 / ALONG).powi(2)).exp();
        let line: Vec<(f64, f64)> = (-steps..=steps)
            .map(|step| (step as f64, weigh(step)))
            .collect();
        let here = [(0.0, 1.0)];
        (0..values.len())
            .map(|cell| {
                let own = values[cell]?;
                let Some(ways) = self.ways[cell] else {
                    return Some(own);
                };
                let [first, second] = ways.map(|way| {
                    if v3::norm(way) < NO_WAY {
                        &here[..]
                    } else {
                        &line[..]
                    }
                });
                let at = self.grid.cell_coords(cell).map(|i| i as f64);
                let (mut sum, mut weights) = (0.0, 0.0);
                for (along, weight) in first {
                    let on_the_first = v3::add_scaled(at, ways[0], *along);
                    for (aside, part) in second {
                        let place = v3::add_scaled(on_the_first, ways[1], *aside);
                        let (value, known) = self.at(values, place);
                        sum += weight * part * value;
                        weights += weight * part * known;
                    }
                }
                Some(if weights > 0.0 { sum / weights } else { own })
            })
            .collect()
    }

    /// The design's `values` at `place`, in voxels from the first one's centre, each
    /// times its trilinear weight, with the weights of those that have one. Beside the
    /// grid that of its nearest voxels.
    fn at(&self, values: &[Option<f64>], place: Vec3) -> (f64, f64) {
        let cells = self.grid.cells;
        let place: Vec3 =
            std::array::from_fn(|d| place[d].clamp(0.0, (cells[d].max(1) - 1) as f64));
        let low = place.map(|p| p.floor() as usize);
        let (mut sum, mut weights) = (0.0, 0.0);
        for corner in 0..8usize {
            let mut weight = 1.0;
            let mut other = low;
            for d in 0..3 {
                let share = place[d] - low[d] as f64;
                if (corner >> d) & 1 == 1 {
                    weight *= share;
                    other[d] += 1;
                } else {
                    weight *= 1.0 - share;
                }
            }
            // One beside the grid has no weight.
            if weight <= 0.0 || (0..3).any(|d| other[d] >= cells[d]) {
                continue;
            }
            let other = self.grid.cell_index(other);
            if let Some(value) = values[other].filter(|_| self.design[other]) {
                sum += weight * value;
                weights += weight;
            }
        }
        (sum, weights)
    }
}

#[cfg(test)]
mod tests {
    use super::super::design::Pipeline;
    use super::*;

    const RADIUS: f64 = 1.5;

    fn grid(cells: [usize; 3]) -> VoxelGrid {
        VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells,
        }
    }

    fn pipeline(grid: VoxelGrid) -> Pipeline {
        let roles = vec![Role::Design; grid.cell_count()];
        Pipeline::new(grid, roles, &[], None, None, None, RADIUS, 1)
    }

    /// The values `x` of all the voxels, evened out along their members.
    fn evened(grid: &VoxelGrid, x: &[f64]) -> Vec<f64> {
        let filtered = pipeline(*grid).forward(x, 0.0).filtered;
        let roles = vec![Role::Design; x.len()];
        let values: Vec<Option<f64>> = x.iter().copied().map(Some).collect();
        Slender::new(grid, &roles, &filtered, RADIUS)
            .evened(&values)
            .into_iter()
            .flatten()
            .collect()
    }

    #[test]
    fn a_slanted_bar_of_whole_voxels_gets_straight() {
        let grid = grid([18, 18, 2]);
        for slope in [0.9, -0.8, 0.55] {
            let line = |i: usize| 8.5 + slope * (i as f64 - 8.5);
            let x: Vec<f64> = (0..grid.cell_count())
                .map(|cell| {
                    let [i, j, _] = grid.cell_coords(cell);
                    let off = (j as f64 - line(i)) / f64::hypot(1.0, slope);
                    if off.abs() < 1.05 { 1.0 } else { 0.0 }
                })
                .collect();
            // How far the bar's middle lies beside its line, from one side to the
            // other, and what there is of it.
            let bar = |x: &[f64]| -> (f64, f64) {
                let (mut low, mut high, mut all) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
                for i in 4..14 {
                    let row = (0..18).map(|j| (j as f64, x[grid.cell_index([i, j, 0])]));
                    let (sum, moment) = row.fold((0.0, 0.0), |(sum, moment), (j, value)| {
                        (sum + value, moment + j * value)
                    });
                    let off = moment / sum - line(i);
                    (low, high, all) = (low.min(off), high.max(off), all + sum);
                }
                (high - low, all)
            };
            let (crooked, volume) = bar(&x);
            let (straight, still) = bar(&evened(&grid, &x));
            assert!(straight < 0.5 * crooked, "{slope}: {straight} of {crooked}");
            assert!(
                (still - volume).abs() < 0.03 * volume,
                "{slope}: {still} of {volume}"
            );
        }
    }

    #[test]
    fn a_straight_bar_keeps_its_section() {
        let grid = grid([16, 10, 7]);
        let x: Vec<f64> = (0..grid.cell_count())
            .map(|cell| {
                let [_, j, k] = grid.cell_coords(cell);
                let inside = (2..8).contains(&j) && (2..5).contains(&k);
                if inside { 1.0 } else { 0.0 }
            })
            .collect();
        let after = evened(&grid, &x);
        for (cell, (before, after)) in x.iter().zip(&after).enumerate() {
            let at = grid.cell_coords(cell);
            assert!((before - after).abs() < 0.2, "{at:?}: {before}, {after}");
        }
        // The same all over: nothing to even out.
        let full = vec![0.7; grid.cell_count()];
        assert_eq!(evened(&grid, &full), full);
    }

    #[test]
    fn a_soft_inside_is_filled_and_the_surface_stays() {
        let grid = grid([12, 6, 2]);
        let mut x: Vec<f64> = (0..grid.cell_count())
            .map(|cell| {
                if grid.cell_coords(cell)[1] < 3 {
                    0.7
                } else {
                    0.0
                }
            })
            .collect();
        x[grid.cell_index([5, 1, 0])] = 0.55;
        let pipeline = pipeline(grid);
        let refilled = pipeline.refilled(&x);
        for (cell, value) in refilled.iter().enumerate() {
            let [i, j, k] = grid.cell_coords(cell);
            match j {
                0 | 1 => assert_eq!(*value, 1.0, "{i} {j} {k}"),
                2 => assert!((0.4..0.8).contains(value), "{i} {j} {k}: {value}"),
                _ => assert_eq!(*value, 0.0, "{i} {j} {k}"),
            }
        }
        let volume = |x: &[f64]| -> f64 {
            let space = vec![true; x.len()];
            super::super::iso::filled_within(&grid, &pipeline.at_level(x, 0.5), 0.5, &space)
                .iter()
                .sum()
        };
        let (before, after) = (volume(&x), volume(&refilled));
        assert!(
            (after - before).abs() < 0.02 * before,
            "{after} of {before}"
        );
    }
}
