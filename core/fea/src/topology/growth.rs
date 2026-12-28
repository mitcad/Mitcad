// SPDX-License-Identifier: MIT
//! A shape's surface moved by its own body's stress (mitcad#6645), for the
//! lightest shape.
//!
//! The voxels do not show every stress of the body made of them: where a
//! member meets what holds or loads it, and along its rounded edges, the body
//! has a tenth to a third more. Tightening the limit of all voxels for the
//! sake of one place makes the whole shape heavier and leaves that place as
//! it is. So the body's own stresses move its surface, place by place:
//! outwards where they are over the limit, inwards where they are under it,
//! as a tree or a bone grows. The method is C. Mattheck and S. Burkhardt's
//! ("A new method of structural shape optimization based on biological
//! growth", Int. J. Fatigue 12, 1990); a member in tension or pressure comes
//! to its limit in a few steps, as in a fully stressed design.
//!
//! - **How much is used at a voxel** is the largest of the body's nodes in it
//!   ([`super::lightest::uses_there`]). A voxel beside the surface takes its
//!   neighbours', [`LAYERS`] voxels far, so that the surface can move there.
//! - **Smoothed:** the nodes' stresses vary from element to element, and a
//!   surface that follows them becomes wavy, which raises the stress in every
//!   trough. So a voxel goes by the mean of what is used within twice the
//!   smallest member's radius.
//! - **A displacement** is a matter of the whole shape and not of a place: the
//!   step gets the least more that keeps it ([`super::stiffen`]).
//! - **A step** changes the voxels' values before the filter by the logarithm
//!   of what is used over the aim, times [`GAIN`], which falls from step to
//!   step ([`DECAY`]) so that the shape settles. Only the voxels about the
//!   surface change ([`BAND`]): were those inside a member to change with
//!   them, the filtered densities would become flat and their level surface
//!   uncertain.
//! - **What is lacking:** the largest stress of all decides whether a body
//!   holds, not the mean. So what the largest one beside a voxel is still off
//!   adds to every step after it ([`CATCH_UP`]): a member grows where it is too
//!   weak and not over its whole length. A place at the design space's edge has
//!   nowhere to grow, and a bent member gets stronger by its whole depth. So
//!   from the first step on that brings the body no nearer ([`NEARER`]), what
//!   the whole body is off adds everywhere instead.
//! - **Fallen apart:** a step after which the body cannot be analysed, or has
//!   clearly less than the best one before it ([`FELL_APART`]), is halved, and
//!   the shape shrinks by smaller steps from then on.

use super::grid::VoxelGrid;

/// The most steps of one design, each an analysis of its body. A thick
/// member comes near its limit in half of them and onto it in the last, with
/// less material than one made evenly thicker from there.
pub const STEPS: usize = 11;
/// How many voxels round the body the surface may move into in one step.
const LAYERS: usize = 3;
/// A voxel changes in full when its filtered density is at least one over
/// this from both 0 and 1, and the less the nearer it is to either.
const BAND: f64 = 5.0;
/// By how much a voxel's value changes with the logarithm of what is used
/// there, the share of it that is left a step later, and the least there is.
/// A tenth of a value moves the surface by about a seventh of a voxel.
const GAIN: f64 = 1.0;
const DECAY: f64 = 0.88;
const LEAST_GAIN: f64 = 0.4 * GAIN;
/// The most a value falls in a step after a body that holds and after one that
/// does not, and the most it rises.
const MOST_AWAY: f64 = 0.08;
const MOST_AWAY_SHORT: f64 = 0.03;
pub const MOST_ADDED: f64 = 0.2;
/// The most that what is used counts, as the logarithm.
const LARGEST_USE: f64 = 0.5;
/// The share of what is lacking that is added to every later step, and the
/// most of it counted at once, as the logarithm.
const CATCH_UP: f64 = 0.5;
const LARGEST_LACK: f64 = 0.2;
/// How far from a voxel, in voxels, the largest use counts for what is lacking
/// there, and the radius the sums of it are averaged in.
const BESIDE: f64 = 1.5;
const LACK_RADIUS: f64 = 2.0;
/// By how much more than the best before it, as the logarithm, a body has that
/// a step brought nearer to its limits.
const NEARER: f64 = 0.02;
/// The logarithm of how much less a body has that fell apart than the best
/// before it, or than what is wanted when that one had more.
pub const FELL_APART: f64 = 0.2;

/// The steps of one design.
pub struct Growth<'a> {
    grid: &'a VoxelGrid,
    /// The radius the uses are averaged in, in voxels.
    radius: f64,
    /// The logarithm of what the body shall have over what is wanted.
    aim: f64,
    steps: usize,
    /// What has been lacking at each voxel, summed over the steps.
    lack: Vec<f64>,
    /// By how much, as the logarithm, the displacement has been over its limit,
    /// summed over the steps.
    moved: f64,
    /// The most a body has had, and whether a step brought none nearer.
    most: f64,
    stalled: bool,
    /// The share of the steps inwards that is left.
    inwards: f64,
}

impl<'a> Growth<'a> {
    /// For a design whose smallest member has the radius `member` (a length).
    pub fn new(grid: &'a VoxelGrid, member: f64, aim: f64) -> Self {
        Self {
            grid,
            radius: 2.0 * member / grid.size,
            aim,
            steps: 0,
            lack: vec![0.0; grid.cell_count()],
            moved: 0.0,
            most: f64::NEG_INFINITY,
            stalled: false,
            inwards: 1.0,
        }
    }

    /// By how much each voxel's value changes for its stress, `uses` being how
    /// much of its limit the body uses at each voxel (none: no node of it
    /// there), `filtered` the voxels' filtered densities and `has` the
    /// logarithms of what the whole body has over what is wanted, of the stress
    /// and of the displacement. None for a voxel too far from the body.
    pub fn step(
        &mut self,
        uses: &[Option<f64>],
        filtered: &[f64],
        has: [f64; 2],
    ) -> Vec<Option<f64>> {
        let [stress, moved] = has;
        if stress <= moved {
            if self.steps > 0 {
                self.catch_up(uses, stress);
            }
            self.most = self.most.max(stress);
        } else if self.steps > 0 {
            let off = (self.aim - moved).clamp(-LARGEST_LACK, LARGEST_LACK);
            self.moved = (self.moved + CATCH_UP * off).max(0.0);
        }
        let gain = (GAIN * DECAY.powi(self.steps as i32)).max(LEAST_GAIN);
        self.steps += 1;
        let most_away = self.inwards
            * if stress.min(moved) >= 0.0 {
                MOST_AWAY
            } else {
                MOST_AWAY_SHORT
            };
        let over: Vec<Option<f64>> = spread(self.grid, uses, LAYERS)
            .into_iter()
            .map(|used| {
                used.map(|used| (used.max(1e-9).ln() + self.aim).clamp(-LARGEST_USE, LARGEST_USE))
            })
            .collect();
        let lack: Vec<Option<f64>> = over
            .iter()
            .zip(&self.lack)
            .map(|(over, lack)| over.map(|_| *lack))
            .collect();
        averaged(self.grid, &over, self.radius)
            .into_iter()
            .zip(averaged(self.grid, &lack, LACK_RADIUS))
            .zip(filtered)
            .map(|((over, lack), value)| {
                let share = about_the_surface(*value);
                let whole = gain * (over? + lack?);
                Some(share * whole.clamp(-most_away, MOST_ADDED))
            })
            .collect()
    }

    /// Adds what a body lacks that has `has`: beside each place what the largest
    /// use there is off, as long as every body is nearer to its limits than the
    /// one before it, else what the whole body is off everywhere.
    fn catch_up(&mut self, uses: &[Option<f64>], has: f64) {
        let part = |off: f64| CATCH_UP * off.clamp(-LARGEST_LACK, LARGEST_LACK);
        self.stalled |= has <= self.most + NEARER;
        if self.stalled {
            let off = part(self.aim - has);
            self.lack.iter_mut().for_each(|lack| *lack += off);
            return;
        }
        for (lack, used) in self.lack.iter_mut().zip(largest(self.grid, uses, BESIDE)) {
            if let Some(used) = used {
                *lack += part(used.max(1e-9).ln() + self.aim);
            }
        }
    }

    /// The share of its limit that the next body's displacement is to use.
    pub fn moves_by(&self) -> f64 {
        (-self.aim - self.moved).exp()
    }

    /// Whether a body that has `has` fell apart in the steps from the best that
    /// had `had` (the logarithms of what they have over what is wanted; none: it
    /// could not be analysed). The steps are shorter after it.
    pub fn fell_apart(&mut self, has: Option<f64>, had: f64) -> bool {
        let fell = has.is_none_or(|has| has < had.min(0.0) - FELL_APART);
        if fell {
            self.inwards *= 0.5;
        }
        fell
    }
}

/// How much of a step a voxel takes whose filtered density is `value`.
pub fn about_the_surface(value: f64) -> f64 {
    (BAND * value.min(1.0 - value)).clamp(0.0, 1.0)
}

/// The voxels that share a face with `cell`.
fn beside(grid: &VoxelGrid, cell: usize) -> impl Iterator<Item = usize> + '_ {
    let at = grid.cell_coords(cell);
    (0..6).filter_map(move |side| {
        let (d, up) = (side / 2, side % 2 == 1);
        let mut other = at;
        other[d] = if up { at[d] + 1 } else { at[d].checked_sub(1)? };
        (other[d] < grid.cells[d]).then(|| grid.cell_index(other))
    })
}

/// `known` with the voxels `layers` far round those that have a value: each
/// takes the largest beside it.
fn spread(grid: &VoxelGrid, known: &[Option<f64>], layers: usize) -> Vec<Option<f64>> {
    let mut out = known.to_vec();
    for _ in 0..layers {
        let before = out.clone();
        for (cell, slot) in out.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = beside(grid, cell)
                    .filter_map(|other| before[other])
                    .reduce(f64::max);
            }
        }
    }
    out
}

/// The voxels nearer than `radius` voxels, as steps along the axes, each with
/// how far inside it lies: the voxel itself first.
fn within(radius: f64) -> Vec<([isize; 3], f64)> {
    let reach = radius.ceil().max(0.0) as isize;
    let mut offsets: Vec<([isize; 3], f64)> = vec![([0; 3], radius.max(1e-9))];
    for k in -reach..=reach {
        for j in -reach..=reach {
            for i in -reach..=reach {
                let weight = radius - ((i * i + j * j + k * k) as f64).sqrt();
                if (i, j, k) != (0, 0, 0) && weight > 0.0 {
                    offsets.push(([i, j, k], weight));
                }
            }
        }
    }
    offsets
}

/// The voxel `offset` away from the one at `at`; none outside the grid.
fn offset_from(grid: &VoxelGrid, at: [usize; 3], offset: [isize; 3]) -> Option<usize> {
    let mut other = [0usize; 3];
    for d in 0..3 {
        other[d] = at[d].checked_add_signed(offset[d])?;
        if other[d] >= grid.cells[d] {
            return None;
        }
    }
    Some(grid.cell_index(other))
}

/// Each value's mean with those within `radius` voxels, weighted by how far
/// inside it they lie; none where there was none.
fn averaged(grid: &VoxelGrid, values: &[Option<f64>], radius: f64) -> Vec<Option<f64>> {
    let offsets = within(radius);
    (0..values.len())
        .map(|cell| {
            values[cell]?;
            let at = grid.cell_coords(cell);
            let (mut sum, mut weights) = (0.0, 0.0);
            for (offset, weight) in &offsets {
                let value = offset_from(grid, at, *offset).and_then(|other| values[other]);
                if let Some(value) = value {
                    sum += weight * value;
                    weights += weight;
                }
            }
            Some(sum / weights)
        })
        .collect()
}

/// The largest value within `radius` voxels of each voxel; none where there is
/// none.
fn largest(grid: &VoxelGrid, values: &[Option<f64>], radius: f64) -> Vec<Option<f64>> {
    let offsets = within(radius);
    (0..values.len())
        .map(|cell| {
            let at = grid.cell_coords(cell);
            offsets
                .iter()
                .filter_map(|(offset, _)| values[offset_from(grid, at, *offset)?])
                .reduce(f64::max)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: VoxelGrid = VoxelGrid {
        origin: [0.0; 3],
        size: 2.0,
        cells: [9, 1, 1],
    };

    #[test]
    fn a_surface_grows_where_too_much_is_used_and_shrinks_elsewhere() {
        // A body in the first five voxels, its first end used up too far.
        let uses: Vec<Option<f64>> = [1.4, 1.0, 0.7, 0.7, 0.7]
            .into_iter()
            .map(Some)
            .chain([None; 4])
            .collect();
        let mut growth = Growth::new(&GRID, 3.0, 0.0);
        let change = growth.step(&uses, &[0.5; 9], [0.1, f64::INFINITY]);
        // Three voxels round the body, no further.
        assert!(change[..8].iter().all(Option::is_some) && change[8].is_none());
        let change: Vec<f64> = change.into_iter().flatten().collect();
        assert!(change[0] > 0.05 && change[7] < -0.05, "{change:?}");
        assert!(change.is_sorted_by(|a, b| a >= b), "{change:?}");
        assert!(change.iter().all(|c| (-MOST_AWAY..=MOST_ADDED).contains(c)));
        // Little is taken from a body that does not hold.
        let mut growth = Growth::new(&GRID, 3.0, 0.0);
        let short = growth.step(&uses, &[0.5; 9], [-0.1, f64::INFINITY]);
        assert_eq!(
            (short[0], short[7]),
            (Some(change[0]), Some(-MOST_AWAY_SHORT))
        );
        // What lies inside a member or far from it stays.
        let filtered = [0.5, 1.0, 0.9, 0.1, 0.0, 0.5, 0.5, 0.5, 0.5];
        let mut growth = Growth::new(&GRID, 3.0, 0.0);
        let part = growth.step(&uses, &filtered, [0.1, f64::INFINITY]);
        assert_eq!(part[0], Some(change[0]));
        assert_eq!([part[1], part[4]].map(|c| c.unwrap().abs()), [0.0; 2]);
        for cell in [2, 3] {
            assert!((part[cell].unwrap() - 0.5 * change[cell]).abs() < 1e-12);
        }
    }

    #[test]
    fn a_weak_place_grows_and_not_the_whole_member() {
        // Its first end too weak, the rest right: nearer after a step.
        let mut uses = [Some(1.0); 9];
        uses[0] = Some(1.2);
        let mut growth = Growth::new(&GRID, 0.0, 0.0);
        growth.step(&uses, &[0.5; 9], [-0.3, f64::INFINITY]);
        growth.step(&uses, &[0.5; 9], [-0.18, f64::INFINITY]);
        let lack = &growth.lack;
        assert!((lack[0] - CATCH_UP * 1.2f64.ln()).abs() < 1e-12, "{lack:?}");
        assert_eq!(lack[0], lack[1]);
        assert!(lack[2..].iter().all(|lack| *lack == 0.0), "{lack:?}");
        // The next step brings it no nearer: the whole member from then on.
        for has in [-0.18, -0.1] {
            let before = growth.lack.clone();
            growth.step(&uses, &[0.5; 9], [has, f64::INFINITY]);
            for (now, before) in growth.lack.iter().zip(&before) {
                assert!((now - before + CATCH_UP * has).abs() < 1e-12);
            }
        }
    }
}
