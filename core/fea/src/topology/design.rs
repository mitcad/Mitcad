// SPDX-License-Identifier: MIT
//! From the design variables to the voxels' densities, and the
//! sensitivities back (mitcad#3281, mitcad#4810), each step from its paper:
//!
//! 1. **Variables:** one per group of design voxels that must stay equal:
//!    a voxel and its mirror images across the symmetry planes, and every
//!    voxel of a line along the extrusion direction.
//! 2. **Density filter** (Bruns and Tortorelli 2001; Bourdin 2001): each
//!    design voxel's density the weighted mean of the variables within the
//!    filter radius, weights `r − distance`, over the voxels of the design
//!    space only. Its radius guides the smallest member (no limit on it).
//! 3. **Heaviside projection** (Wang, Lazarov and Sigmund 2011):
//!    `(tanh(βη) + tanh(β(ρ̃ − η))) / (tanh(βη) + tanh(β(1 − η)))`,
//!    `η = ½`, β raised during the optimisation, so that the result is
//!    solid or void.
//! 4. **Milling direction:** a tool coming along a direction reaches a
//!    voxel only through voids, so the density may only grow along it:
//!    each voxel's density is the largest of the voxels before it on its
//!    line (the cumulative maximum; its sensitivity goes to the voxel it
//!    came from). Milled from both sides, a void must open to one of the
//!    two ends: the density is the smaller of the cumulative maxima from
//!    either end (it rises and then falls along the line).
//! 5. **Overhang** for additive manufacturing (Langelaar, "An additive
//!    manufacturing filter for topology optimization of print-ready
//!    designs", 2017): layer by layer from the build plate, a voxel's
//!    printed density is the smooth minimum of its density and the smooth
//!    maximum of the printed densities that support it in the layer below
//!    (the voxels whose centres lie within the overhang cone about the
//!    build direction: under 45° along an axis, the one below and its four
//!    neighbours), `smax = (Σ xᵖ)^(1/Q)`, `Q = P + ln n / ln ξ₀`,
//!    `P = 40`, `ξ₀ = ½`, `smin = ½ (x + y − √((x − y)² + ε) + √ε)`,
//!    `ε = 10⁻⁴`.
//!
//! **Directions** (mitcad#4810) may be any unit vector, not only along X,
//! Y or Z. The voxels are ordered along a direction by the grid axis it
//! runs most along (its main axis): one layer of voxels per step along
//! it. A line along the direction is the voxels whose centres, moved back
//! along the direction to the first layer, round to the same voxel there;
//! each layer has at most one voxel of a line, and along an axis the lines
//! are the grid's columns. An extruded design's filter works within the
//! layers, weighted by the distance across the direction, so that the
//! filtered densities stay equal along each line. A printed voxel's
//! supports are the voxels of the layer below within the cone (always the
//! one nearest to the build direction); the build plate is the plane across
//! the build direction through the lowest voxel of the design space, and
//! the voxels within one voxel of it rest on it.
//!
//! Preserved voxels are 1 and void ones 0 throughout.

use std::collections::HashMap;

use mitcad_vec3::Vec3;

use super::grid::{Role, VoxelGrid};
use super::iso::filled_within;
use super::operator::workers;

/// A direction of a manufacturing constraint: a unit vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Direction(Vec3);

impl Direction {
    /// The unit vector along `vector`; none when it is zero or not finite.
    pub fn new(vector: Vec3) -> Option<Self> {
        mitcad_vec3::unit_above(vector, 1e-12).map(Self)
    }

    /// Along axis `axis` (0, 1, 2: X, Y, Z), towards larger coordinates
    /// when `positive`.
    pub fn axis(axis: usize, positive: bool) -> Self {
        let mut v = [0.0; 3];
        v[axis.min(2)] = if positive { 1.0 } else { -1.0 };
        Self(v)
    }

    /// The unit vector.
    pub fn vector(self) -> Vec3 {
        self.0
    }

    /// The axis it runs along, when it runs along one exactly.
    pub fn along_axis(self) -> Option<usize> {
        (0..3).find(|&d| self.0[d].abs() == 1.0)
    }
}

/// A milling direction: the direction the tool moves in, and whether it
/// also comes from the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Milling {
    pub direction: Direction,
    pub two_sided: bool,
}

const SMAX_P: f64 = 40.0;
const SMAX_XI0: f64 = 0.5;
const SMIN_EPS: f64 = 1e-4;
const ETA: f64 = 0.5;
/// By how much of a voxel the surface cut at a level moves for a filtered
/// density's change of 1: beside a straight edge the filter's densities change
/// by about 0.7 from voxel to voxel.
const FILLED_BY: f64 = 1.0 / 0.7;
/// The fewest weights the filter adds up that are worth a thread of their
/// own.
const WEIGHTS_PER_THREAD: usize = 1 << 19;
/// The farthest a support may lie across the build direction, in voxels.
const SUPPORT_REACH: isize = 8;

/// A direction on the grid: its main axis (the one it runs most along),
/// whether it runs towards larger coordinates on it, and its sideways
/// movement per step along the main axis on the two other axes.
#[derive(Clone, Copy, Debug)]
struct Frame {
    axis: usize,
    positive: bool,
    slope: [f64; 2],
    vector: Vec3,
}

impl Frame {
    fn of(direction: Direction) -> Self {
        let v = direction.vector();
        let axis = (0..3)
            .max_by(|&a, &b| v[a].abs().total_cmp(&v[b].abs()))
            .unwrap_or(2);
        let [a, b] = other_axes(axis);
        let along = v[axis].abs();
        Self {
            axis,
            positive: v[axis] > 0.0,
            slope: [v[a] / along, v[b] / along],
            vector: v,
        }
    }

    /// The step of a voxel along the direction: its layer, from the first.
    fn step(&self, ijk: [usize; 3], cells: [usize; 3]) -> usize {
        if self.positive {
            ijk[self.axis]
        } else {
            cells[self.axis] - 1 - ijk[self.axis]
        }
    }

    /// The line of a voxel: where its centre lies in the first layer when
    /// moved back along the direction, rounded to a voxel.
    fn line(&self, ijk: [usize; 3], cells: [usize; 3]) -> [i64; 2] {
        let [a, b] = other_axes(self.axis);
        let t = self.step(ijk, cells) as f64;
        [
            (ijk[a] as f64 - t * self.slope[0] + 0.5).floor() as i64,
            (ijk[b] as f64 - t * self.slope[1] + 0.5).floor() as i64,
        ]
    }

    /// The voxels in layers, from the first along the direction: each
    /// layer's voxels with the first of the two other axes fastest.
    fn layers(&self, grid: &VoxelGrid) -> Vec<Vec<usize>> {
        let axis = self.axis;
        let [a, b] = other_axes(axis);
        let cells = grid.cells;
        (0..cells[axis])
            .map(|s| {
                let level = if self.positive {
                    s
                } else {
                    cells[axis] - 1 - s
                };
                let mut layer = Vec::with_capacity(cells[a] * cells[b]);
                for j in 0..cells[b] {
                    for i in 0..cells[a] {
                        let mut ijk = [0; 3];
                        ijk[a] = i;
                        ijk[b] = j;
                        ijk[axis] = level;
                        layer.push(grid.cell_index(ijk));
                    }
                }
                layer
            })
            .collect()
    }

    /// The lines along the direction, each with its voxels from the first
    /// layer on (at most one per layer).
    fn lines(&self, grid: &VoxelGrid) -> Vec<Vec<usize>> {
        let mut index: HashMap<[i64; 2], usize> = HashMap::new();
        let mut lines: Vec<Vec<usize>> = Vec::new();
        for layer in self.layers(grid) {
            for cell in layer {
                let key = self.line(grid.cell_coords(cell), grid.cells);
                let line = *index.entry(key).or_insert_with(|| {
                    lines.push(Vec::new());
                    lines.len() - 1
                });
                lines[line].push(cell);
            }
        }
        lines
    }
}

/// The Heaviside projection of one β; β 0: none.
#[derive(Clone, Copy, Debug)]
struct Projection {
    beta: f64,
    /// `tanh(βη)`.
    low: f64,
    denominator: f64,
}

impl Projection {
    fn new(beta: f64) -> Self {
        let low = (beta * ETA).tanh();
        Self {
            beta,
            low,
            denominator: low + (beta * (1.0 - ETA)).tanh(),
        }
    }

    fn value(&self, filtered: f64) -> f64 {
        if self.beta <= 0.0 {
            return filtered;
        }
        (self.low + (self.beta * (filtered - ETA)).tanh()) / self.denominator
    }

    /// The derivative of [`Self::value`].
    fn slope(&self, filtered: f64) -> f64 {
        if self.beta <= 0.0 {
            return 1.0;
        }
        let t = (self.beta * (filtered - ETA)).tanh();
        self.beta * (1.0 - t * t) / self.denominator
    }
}

/// The overhang filter's set-up: the build direction, the voxels in layers
/// along it, the offsets (on the two other axes) of the supports in the
/// layer below, and the voxels that rest on the build plate.
struct Overhang {
    frame: Frame,
    layers: Vec<Vec<usize>>,
    offsets: Vec<[isize; 2]>,
    on_plate: Vec<bool>,
}

/// The pipeline of one grid and set-up.
pub struct Pipeline {
    grid: VoxelGrid,
    roles: Vec<Role>,
    /// The variable of each design voxel (`u32::MAX` for the others).
    variable: Vec<u32>,
    /// The number of variables.
    variables: usize,
    /// The filter's neighbour offsets and weights (the voxel itself
    /// first).
    offsets: Vec<([isize; 3], f64)>,
    /// Each design voxel's sum of weights over the design space (of the
    /// others, no meaning).
    weight_sums: Vec<f64>,
    /// The lines along the milling direction and whether the tool comes
    /// from both ends.
    milling: Option<(Vec<Vec<usize>>, bool)>,
    overhang: Option<Overhang>,
    threads: usize,
}

/// The intermediate densities of one evaluation, for the sensitivities.
pub struct Densities {
    /// The filtered densities (all voxels).
    pub filtered: Vec<f64>,
    /// After the projection.
    pub projected: Vec<f64>,
    /// After the milling constraint: each voxel's source.
    milled_from: Vec<u32>,
    /// After the milling constraint.
    pub milled: Vec<f64>,
    /// The overhang filter's support maximum of each voxel (above the
    /// build plate).
    support: Vec<f64>,
    /// The densities the analysis uses.
    pub physical: Vec<f64>,
    beta: f64,
}

impl Pipeline {
    /// The pipeline of `roles` on `grid`: mirror planes (axis, the cell
    /// index the plane lies at), an extrusion direction, a milling
    /// direction, an overhang (build direction, angle from the build plate
    /// in radians) and the filter radius (in lengths).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        grid: VoxelGrid,
        roles: Vec<Role>,
        mirrors: &[(usize, usize)],
        extrusion: Option<Direction>,
        milling: Option<Milling>,
        overhang: Option<(Direction, f64)>,
        radius: f64,
        threads: usize,
    ) -> Self {
        let count = grid.cell_count();
        // Union–find over the design voxels.
        let mut parent: Vec<u32> = (0..count as u32).collect();
        fn find(parent: &mut [u32], mut i: u32) -> u32 {
            while parent[i as usize] != i {
                let up = parent[parent[i as usize] as usize];
                parent[i as usize] = up;
                i = up;
            }
            i
        }
        let join = |parent: &mut Vec<u32>, a: usize, b: usize| {
            let (ra, rb) = (find(parent, a as u32), find(parent, b as u32));
            if ra != rb {
                parent[ra.max(rb) as usize] = ra.min(rb);
            }
        };
        for cell in 0..count {
            if roles[cell] != Role::Design {
                continue;
            }
            let ijk = grid.cell_coords(cell);
            for &(axis, at) in mirrors {
                let i = ijk[axis];
                if i < 2 * at {
                    let mut other = ijk;
                    other[axis] = 2 * at - 1 - i;
                    let other = grid.cell_index(other);
                    if roles[other] == Role::Design {
                        join(&mut parent, cell, other);
                    }
                }
            }
        }
        let extruded = extrusion.map(Frame::of);
        if let Some(frame) = &extruded {
            // Each design voxel joined with the design voxel before it on
            // its line.
            for line in frame.lines(&grid) {
                let mut last: Option<usize> = None;
                for cell in line {
                    if roles[cell] != Role::Design {
                        continue;
                    }
                    if let Some(before) = last {
                        join(&mut parent, cell, before);
                    }
                    last = Some(cell);
                }
            }
        }
        let mut variable = vec![u32::MAX; count];
        let mut numbers = vec![u32::MAX; count];
        let mut variables = 0u32;
        for cell in 0..count {
            if roles[cell] != Role::Design {
                continue;
            }
            let root = find(&mut parent, cell as u32) as usize;
            if numbers[root] == u32::MAX {
                numbers[root] = variables;
                variables += 1;
            }
            variable[cell] = numbers[root];
        }
        let offsets = filter_offsets(&grid, radius, extruded.as_ref());
        let overhang = overhang.map(|(direction, angle)| {
            let frame = Frame::of(direction);
            Overhang {
                offsets: support_offsets(&frame, angle),
                on_plate: on_plate(&grid, &roles, &frame),
                layers: frame.layers(&grid),
                frame,
            }
        });
        let milling = milling.map(|m| (Frame::of(m.direction).lines(&grid), m.two_sided));
        let mut pipeline = Self {
            grid,
            roles,
            variable,
            variables: variables as usize,
            offsets,
            weight_sums: Vec::new(),
            milling,
            overhang,
            threads,
        };
        let space: Vec<f64> = pipeline
            .roles
            .iter()
            .map(|role| if *role == Role::Void { 0.0 } else { 1.0 })
            .collect();
        pipeline.weight_sums = pipeline.weighted_sums(&space);
        pipeline
    }

    /// The number of design variables.
    pub fn variables(&self) -> usize {
        self.variables
    }

    /// Whether the physical densities are a linear function of the variables
    /// with the projection's `beta` (but for what the preserved voxels add):
    /// the filter alone, no projection, milling or overhang.
    pub fn is_linear(&self, beta: f64) -> bool {
        beta <= 0.0 && self.milling.is_none() && self.overhang.is_none()
    }

    /// The voxels' roles.
    pub fn roles(&self) -> &[Role] {
        &self.roles
    }

    /// The variable of a design voxel.
    pub fn variable_of(&self, cell: usize) -> Option<usize> {
        match self.variable[cell] {
            u32::MAX => None,
            v => Some(v as usize),
        }
    }

    /// The filter's sum `Σ w values` over the voxels within its radius, at
    /// every design voxel (the others' sums have no meaning). `values` is 0
    /// where a voxel does not count. A line of voxels along X at a time, an
    /// offset after the other over the whole line (mitcad#6549).
    fn weighted_sums(&self, values: &[f64]) -> Vec<f64> {
        let [nx, ny, nz] = self.grid.cells;
        let mut sums = vec![0.0; values.len()];
        let add = |line: usize, sums: &mut [f64]| {
            let own = line * nx..(line + 1) * nx;
            if !self.roles[own].contains(&Role::Design) {
                return;
            }
            let (j, k) = ((line % ny) as isize, (line / ny) as isize);
            for &([di, dj, dk], w) in &self.offsets {
                let (j, k) = (j + dj, k + dk);
                if j < 0 || j >= ny as isize || k < 0 || k >= nz as isize {
                    continue;
                }
                let start = nx * (j as usize + ny * k as usize);
                let from = &values[start..start + nx];
                // Voxel i takes the value of i + di.
                let shift = di.unsigned_abs().min(nx);
                let (to, from) = if di >= 0 {
                    (&mut sums[..nx - shift], &from[shift..])
                } else {
                    (&mut sums[shift..], &from[..nx - shift])
                };
                for (sum, value) in to.iter_mut().zip(from) {
                    *sum += w * value;
                }
            }
        };
        let weights = values.len() * self.offsets.len();
        let per = (ny * nz).div_ceil(workers(self.threads, weights, WEIGHTS_PER_THREAD));
        if per == ny * nz {
            for (line, sums) in sums.chunks_mut(nx).enumerate() {
                add(line, sums);
            }
            return sums;
        }
        std::thread::scope(|scope| {
            for (t, part) in sums.chunks_mut(per * nx).enumerate() {
                let add = &add;
                scope.spawn(move || {
                    for (line, sums) in part.chunks_mut(nx).enumerate() {
                        add(t * per + line, sums);
                    }
                });
            }
        });
        sums
    }

    /// Each voxel's value before the filter: its variable, 1 preserved,
    /// 0 void.
    fn cell_values(&self, x: &[f64]) -> Vec<f64> {
        (0..self.grid.cell_count())
            .map(|cell| match self.roles[cell] {
                Role::Void => 0.0,
                Role::Solid => 1.0,
                Role::Design => x[self.variable[cell] as usize],
            })
            .collect()
    }

    /// The densities of the variables `x` with the projection's `beta`.
    pub fn forward(&self, x: &[f64], beta: f64) -> Densities {
        let projection = Projection::new(beta);
        self.through(x, beta, &|value| projection.value(value))
    }

    /// The physical densities of the variables `x` whose value ½ lies where
    /// the filtered densities pass `level` (above 0, below 1), and which
    /// change with them as evenly: a surface cut at ½ is then the filtered
    /// densities' own level surface, which moves with `level` without the
    /// voxels' steps. A lower level makes every member evenly thicker, a
    /// higher one thinner, as the dilated and eroded designs of F. Wang,
    /// B. S. Lazarov and O. Sigmund, "On projection methods, convergence and
    /// robust formulations in topology optimization", Struct. Multidisc.
    /// Optim. 43, 2011, which move the projection's threshold.
    pub fn at_level(&self, x: &[f64], level: f64) -> Vec<f64> {
        self.through(x, 0.0, &|value| {
            if value < level {
                0.5 * value / level
            } else {
                0.5 + 0.5 * (value - level) / (1.0 - level)
            }
        })
        .physical
    }

    /// The mean of each variable's voxels.
    pub fn means(&self, values: &[f64]) -> Vec<f64> {
        let mut sums = vec![(0.0f64, 0.0f64); self.variables];
        for (cell, value) in values.iter().enumerate() {
            if let Some(variable) = self.variable_of(cell) {
                let (sum, count) = &mut sums[variable];
                *sum += *value;
                *count += 1.0;
            }
        }
        sums.into_iter()
            .map(|(sum, count)| sum / count.max(1.0))
            .collect()
    }

    /// The variables of the same shape as those of `x` give cut at ½, each as full
    /// as that shape fills its voxels (mitcad#7197): 1 inside it, 0 outside, a part
    /// of it on its surface.
    ///
    /// The projection asks no more of a voxel once its filtered density is about
    /// two thirds. So the inside of an optimised design is left anywhere above
    /// that, and a surface that moves by the filtered densities opens pits in it.
    ///
    /// Filtered, a thin member would get thinner, as less than all lies on the
    /// other side of its surface. What each voxel then lacks is added once.
    pub fn refilled(&self, x: &[f64]) -> Vec<f64> {
        let space: Vec<bool> = self.roles.iter().map(|role| *role != Role::Void).collect();
        let full = |x: &[f64]| {
            let density = self.at_level(x, ETA);
            self.means(&filled_within(&self.grid, &density, ETA, &space))
        };
        let wanted = full(x);
        let reached = full(&wanted);
        wanted
            .iter()
            .zip(reached)
            .map(|(wanted, reached)| (2.0 * wanted - reached).clamp(0.0, 1.0))
            .collect()
    }

    /// How full each voxel of the body is that is cut at `level`
    /// ([`Pipeline::at_level`]), about: ½ where its filtered density is the
    /// level, full or empty half a voxel inside or outside the surface
    /// ([`FILLED_BY`]).
    pub fn filled(&self, x: &[f64], level: f64) -> Densities {
        self.through(x, 0.0, &|value| {
            (0.5 + FILLED_BY * (value - level)).clamp(0.0, 1.0)
        })
    }

    /// The derivatives to the variables of a function whose derivatives to
    /// [`Pipeline::filled`]'s densities are `d_physical`.
    pub fn backward_filled(&self, filled: &Densities, level: f64, d_physical: &[f64]) -> Vec<f64> {
        self.backward_by(filled, d_physical, &|value| {
            if (FILLED_BY * (value - level)).abs() < 0.5 {
                FILLED_BY
            } else {
                0.0
            }
        })
    }

    /// The densities of the variables `x`, their filtered values projected by
    /// `project`, whose steepness is `beta`.
    fn through(&self, x: &[f64], beta: f64, project: &dyn Fn(f64) -> f64) -> Densities {
        let values = self.cell_values(x);
        // Void voxels have the value 0: they add nothing.
        let mut filtered = self.weighted_sums(&values);
        for (cell, sum) in filtered.iter_mut().enumerate() {
            *sum = match self.roles[cell] {
                Role::Design => *sum / self.weight_sums[cell],
                _ => values[cell],
            };
        }
        let projected: Vec<f64> = filtered
            .iter()
            .zip(&self.roles)
            .map(|(&value, role)| match role {
                Role::Design => project(value),
                _ => value,
            })
            .collect();
        // Milling: the cumulative maximum from the tool's side; from both
        // sides, the smaller of the two.
        let mut milled = projected.clone();
        let mut milled_from: Vec<u32> = (0..projected.len() as u32).collect();
        if let Some((lines, two_sided)) = &self.milling {
            for line in lines {
                let forward = self.running_maximum(line.iter().copied(), &projected);
                if !two_sided {
                    for (&cell, best) in line.iter().zip(forward) {
                        if let Some(b) = best
                            && self.roles[cell] == Role::Design
                        {
                            milled[cell] = projected[b];
                            milled_from[cell] = b as u32;
                        }
                    }
                    continue;
                }
                let mut backward = self.running_maximum(line.iter().rev().copied(), &projected);
                backward.reverse();
                for ((&cell, ahead), behind) in line.iter().zip(forward).zip(backward) {
                    if self.roles[cell] != Role::Design {
                        continue;
                    }
                    let source = match (ahead, behind) {
                        (Some(a), Some(b)) if projected[b] < projected[a] => b,
                        (Some(a), _) => a,
                        (None, Some(b)) => b,
                        (None, None) => cell,
                    };
                    milled[cell] = projected[source];
                    milled_from[cell] = source as u32;
                }
            }
        }
        // Overhang: layer by layer from the plate.
        let mut physical = milled.clone();
        let mut support = vec![0.0; physical.len()];
        if let Some(overhang) = &self.overhang {
            let layers = &overhang.layers;
            let mut supports: Vec<f64> = Vec::new();
            for (index, layer) in layers.iter().enumerate().skip(1) {
                let below = &layers[index - 1];
                for (position, &cell) in layer.iter().enumerate() {
                    if self.roles[cell] != Role::Design || overhang.on_plate[cell] {
                        continue;
                    }
                    supports.clear();
                    supports.extend(
                        self.supporting(overhang, position)
                            .map(|p| physical[below[p]]),
                    );
                    let smax = smooth_max(&supports).0;
                    support[cell] = smax;
                    physical[cell] = smooth_min(milled[cell], smax).0;
                }
            }
        }
        Densities {
            filtered,
            projected,
            milled_from,
            milled,
            support,
            physical,
            beta,
        }
    }

    /// Along a line's voxels in the order given, the voxel with the largest
    /// density so far (void voxels, off the design space, are passed over
    /// and have none of their own).
    fn running_maximum(
        &self,
        cells: impl Iterator<Item = usize>,
        values: &[f64],
    ) -> Vec<Option<usize>> {
        let mut best: Option<usize> = None;
        cells
            .map(|cell| {
                if self.roles[cell] != Role::Void && best.is_none_or(|b| values[cell] > values[b]) {
                    best = Some(cell);
                }
                best
            })
            .collect()
    }

    /// The positions in the layer below that support `position` (an index
    /// in its layer, the first of the two other axes fastest).
    fn supporting<'a>(
        &'a self,
        overhang: &'a Overhang,
        position: usize,
    ) -> impl Iterator<Item = usize> + 'a {
        let [a, b] = other_axes(overhang.frame.axis);
        let (na, nb) = (self.grid.cells[a] as isize, self.grid.cells[b] as isize);
        let (i, j) = ((position as isize) % na, (position as isize) / na);
        overhang.offsets.iter().filter_map(move |&[da, db]| {
            let (p, q) = (i + da, j + db);
            (p >= 0 && p < na && q >= 0 && q < nb).then_some((p + na * q) as usize)
        })
    }

    /// The sensitivities of a function of the physical densities with
    /// respect to the variables, from its sensitivities `d_physical` to
    /// the physical densities.
    pub fn backward(&self, densities: &Densities, d_physical: &[f64]) -> Vec<f64> {
        let projection = Projection::new(densities.beta);
        self.backward_by(densities, d_physical, &|value| projection.slope(value))
    }

    /// [`Pipeline::backward`] through a projection with the derivative `slope`.
    fn backward_by(
        &self,
        densities: &Densities,
        d_physical: &[f64],
        slope: &dyn Fn(f64) -> f64,
    ) -> Vec<f64> {
        let count = self.grid.cell_count();
        // Through the overhang filter, layers from the top down.
        let mut d_milled = d_physical.to_vec();
        if let Some(overhang) = &self.overhang {
            let layers = &overhang.layers;
            let mut d_xi = d_physical.to_vec();
            for index in (0..layers.len()).rev() {
                let layer = &layers[index];
                for (position, &cell) in layer.iter().enumerate() {
                    if self.roles[cell] != Role::Design {
                        d_milled[cell] = 0.0;
                        continue;
                    }
                    if index == 0 || overhang.on_plate[cell] {
                        d_milled[cell] = d_xi[cell];
                        continue;
                    }
                    let below = &layers[index - 1];
                    let g = d_xi[cell];
                    let (_, (d_x, d_y)) =
                        smooth_min(densities.milled[cell], densities.support[cell]);
                    d_milled[cell] = g * d_x;
                    let positions: Vec<usize> = self.supporting(overhang, position).collect();
                    let supports: Vec<f64> = positions
                        .iter()
                        .map(|&p| densities.physical[below[p]])
                        .collect();
                    let (_, common) = smooth_max(&supports);
                    for (&p, support) in positions.iter().zip(&supports) {
                        let d = common * support.max(0.0).powf(SMAX_P - 1.0);
                        let under = below[p];
                        if self.roles[under] == Role::Design {
                            d_xi[under] += g * d_y * d;
                        }
                    }
                }
            }
        }
        // Through the milling constraint.
        let mut d_projected = vec![0.0; count];
        for cell in 0..count {
            if self.roles[cell] == Role::Design {
                d_projected[densities.milled_from[cell] as usize] += d_milled[cell];
            }
        }
        // Through the projection.
        // Over each voxel's sum of weights, by which the filter divides.
        let d_filtered: Vec<f64> = (0..count)
            .map(|cell| match self.roles[cell] {
                Role::Design => {
                    d_projected[cell] * slope(densities.filtered[cell]) / self.weight_sums[cell]
                }
                _ => 0.0,
            })
            .collect();
        // Through the filter (its transpose: the weights are symmetric).
        let d_values = self.weighted_sums(&d_filtered);
        // Summed over each variable's voxels.
        let mut d_x = vec![0.0; self.variables];
        for cell in 0..count {
            if let Some(v) = self.variable_of(cell) {
                d_x[v] += d_values[cell];
            }
        }
        d_x
    }
}

/// The filter's offsets (in voxels) with their weights `r − distance`, the
/// voxel itself first; none farther than the grid reaches. With an
/// extrusion, within the layers across its main axis only, the distance
/// measured across the direction: the filtered densities then stay equal
/// along its lines.
fn filter_offsets(
    grid: &VoxelGrid,
    radius: f64,
    extruded: Option<&Frame>,
) -> Vec<([isize; 3], f64)> {
    let h = grid.size;
    let across = extruded.map_or(1.0, |f| f.vector[f.axis].abs());
    let reach = (radius / (h * across)).ceil().max(0.0) as isize;
    let reach: [isize; 3] = std::array::from_fn(|d| {
        if extruded.is_some_and(|f| f.axis == d) {
            0
        } else {
            reach.min(grid.cells[d] as isize - 1).max(0)
        }
    });
    let mut offsets = vec![([0isize; 3], radius.max(h * 1e-9))];
    for dk in -reach[2]..=reach[2] {
        for dj in -reach[1]..=reach[1] {
            for di in -reach[0]..=reach[0] {
                if (di, dj, dk) == (0, 0, 0) {
                    continue;
                }
                let v = [di as f64, dj as f64, dk as f64];
                let length = match extruded {
                    None => mitcad_vec3::norm(v),
                    Some(frame) => {
                        let along = mitcad_vec3::dot(v, frame.vector);
                        (mitcad_vec3::dot(v, v) - along * along).max(0.0).sqrt()
                    }
                };
                let distance = length * h;
                if distance < radius {
                    offsets.push(([di, dj, dk], radius - distance));
                }
            }
        }
    }
    offsets
}

/// The offsets (on the two other axes) of the voxels in the layer below
/// that support a voxel printed along `frame` with overhangs no flatter
/// than `angle` (radians from the build plate): those whose centres lie
/// within the cone of half-angle 90° − `angle` about the build direction,
/// and always the one nearest to the build direction.
fn support_offsets(frame: &Frame, angle: f64) -> Vec<[isize; 2]> {
    let [a, b] = other_axes(frame.axis);
    let sin = angle.sin();
    let step = if frame.positive { 1.0 } else { -1.0 };
    // From the support up to the voxel: one step along the main axis, and
    // back across by the offset.
    let rise = |da: isize, db: isize| {
        let mut w = [0.0; 3];
        w[frame.axis] = step;
        w[a] = -(da as f64);
        w[b] = -(db as f64);
        w
    };
    let centre = [
        (-frame.slope[0]).round() as isize,
        (-frame.slope[1]).round() as isize,
    ];
    let mut offsets: Vec<[isize; 2]> = Vec::new();
    let mut nearest: Option<([isize; 2], f64)> = None;
    for db in centre[1] - SUPPORT_REACH..=centre[1] + SUPPORT_REACH {
        for da in centre[0] - SUPPORT_REACH..=centre[0] + SUPPORT_REACH {
            let w = rise(da, db);
            let length = mitcad_vec3::norm(w);
            let along = mitcad_vec3::dot(w, frame.vector);
            if along >= length * sin - 1e-9 {
                offsets.push([da, db]);
            }
            let cosine = along / length;
            if nearest.is_none_or(|(_, best)| cosine > best + 1e-12) {
                nearest = Some(([da, db], cosine));
            }
        }
    }
    if let Some((offset, _)) = nearest
        && !offsets.contains(&offset)
    {
        offsets.push(offset);
    }
    // The one straight below first, as along an axis.
    offsets.sort_by_key(|&[da, db]| ((da - centre[0]).abs() + (db - centre[1]).abs(), db, da));
    offsets
}

/// The flattest overhang (radians from the build plate) the filter allows
/// for an asked `angle`: that of its flattest support. The supports are
/// voxels of one layer below, so only some angles can be held: built along
/// an axis, a diagonal one at 35.3°, one along an axis at 45° and, for any
/// angle over that, only the voxel straight below at 90°. A build direction
/// at a slant always has one support, which may be flatter than asked.
pub fn held_overhang(build: Direction, angle: f64) -> f64 {
    let frame = Frame::of(build);
    let [a, b] = other_axes(frame.axis);
    support_offsets(&frame, angle)
        .iter()
        .map(|&[da, db]| {
            let mut up = [0.0; 3];
            up[frame.axis] = if frame.positive { 1.0 } else { -1.0 };
            up[a] = -(da as f64);
            up[b] = -(db as f64);
            let sine = mitcad_vec3::dot(up, frame.vector) / mitcad_vec3::norm(up);
            sine.clamp(-1.0, 1.0).asin()
        })
        .fold(std::f64::consts::FRAC_PI_2, f64::min)
}

/// The voxels that rest on the build plate: the plate lies across the
/// build direction through the lowest voxel of the design space, and a
/// voxel within one voxel of it (measured along the build direction) rests
/// on it.
fn on_plate(grid: &VoxelGrid, roles: &[Role], frame: &Frame) -> Vec<bool> {
    let height = |cell: usize| {
        let ijk = grid.cell_coords(cell);
        (0..3).map(|d| ijk[d] as f64 * frame.vector[d]).sum::<f64>()
    };
    let lowest = (0..grid.cell_count())
        .filter(|&cell| roles[cell] != Role::Void)
        .map(height)
        .fold(f64::INFINITY, f64::min);
    (0..grid.cell_count())
        .map(|cell| height(cell) - lowest < 1.0 - 1e-9)
        .collect()
}

/// The two axes other than `axis`, in order.
fn other_axes(axis: usize) -> [usize; 2] {
    match axis {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

/// Langelaar's smooth maximum, and the factor `c` of its derivatives
/// `c max(vᵢ, 0)^(P − 1)`.
fn smooth_max(values: &[f64]) -> (f64, f64) {
    let n = values.len().max(1) as f64;
    let q = SMAX_P + n.ln() / SMAX_XI0.ln();
    let sum: f64 = values.iter().map(|v| v.max(0.0).powf(SMAX_P)).sum();
    if sum <= 1e-300 {
        return (0.0, 0.0);
    }
    let value = sum.powf(1.0 / q);
    (value, value / (q * sum) * SMAX_P)
}

/// Langelaar's smooth minimum of `x` and `y` and its derivatives.
fn smooth_min(x: f64, y: f64) -> (f64, (f64, f64)) {
    let root = ((x - y) * (x - y) + SMIN_EPS).sqrt();
    let value = 0.5 * (x + y - root + SMIN_EPS.sqrt());
    let slope = (x - y) / root;
    (value, (0.5 * (1.0 - slope), 0.5 * (1.0 + slope)))
}
