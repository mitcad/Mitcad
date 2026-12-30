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
//! - **Each side by itself** (mitcad#7197): that mean takes a thin member's two
//!   sides together. A bar made of voxels is not quite straight, and one whose
//!   middle is off its force's line by `e` has `1 ± 6 e / t` times its stress on
//!   them (`t` thick): 40 % more for a seventh of a voxel in a bar of two. By the
//!   mean it only got thicker. So the voxels on one side also go by how far the
//!   mean of their own side ([`by_side`]) is off the mean of all ([`OWN_SIDE`]):
//!   the bar moves towards its more used side and gets straight.
//! - **A displacement** is a matter of the whole shape and not of a place: the
//!   step gets the least more that keeps it ([`super::stiffen`]).
//! - **A step** changes the voxels' values before the filter by the logarithm
//!   of what is used over the aim, times [`GAIN`], which falls from step to
//!   step ([`DECAY`]) so that the shape settles. Only the voxels about the
//!   surface change ([`BAND`]): were those inside a member to change with
//!   them, the filtered densities would become flat and their level surface
//!   uncertain.
//! - **By the thickness** (mitcad#7197): a member whose surface moves by `δ` on
//!   either side gets stronger by `δ` over its volume per surface, so a thin one
//!   by more than a thick one. By one gain for all, members of one or two voxels
//!   got half as much volume again in the first step and then went back and
//!   forth. So the step of a member under three voxels thick is no larger than
//!   the one that brings a pulled bar onto its limit ([`by_thickness`]).
//! - **What is lacking:** the largest stress of all decides whether a body
//!   holds, not the mean. So what the largest one beside a voxel is still off
//!   adds to every step after it ([`CATCH_UP`]): a member grows where it is too
//!   weak and not over its whole length. A place at the design space's edge has
//!   nowhere to grow, and a bent member gets stronger by its whole depth. So
//!   each step that brings the body no nearer ([`NEARER`]) doubles how far
//!   round its weak places what they are off adds. Added everywhere instead, a
//!   few weak places would make long bars thicker from end to end
//!   (mitcad#7197). What a body has too much is taken away everywhere then.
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
/// A tenth of a value moves the surface by about a seventh of a voxel
/// ([`A_VOXEL`]).
const GAIN: f64 = 1.0;
/// By how much a voxel's value changes for the surface to move by a voxel.
const A_VOXEL: f64 = 0.7;
const DECAY: f64 = 0.88;
const LEAST_GAIN: f64 = 0.4 * GAIN;
/// The most a value falls in a step after a body that holds and after one that
/// does not, and the most it rises.
const MOST_AWAY: f64 = 0.08;
const MOST_AWAY_SHORT: f64 = 0.03;
pub const MOST_ADDED: f64 = 0.2;
/// The share of a side's own step that is taken: for a bar `t` thick a use over
/// the mean by `6 e / t` on one side, and under it on the other, asks both
/// surfaces to move by `e`, a third of the `t / 2` times it that a use over the
/// limit asks for on both. A half, as the full voxels beside the surface cannot
/// take their part.
const OWN_SIDE: f64 = 0.5;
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
    /// The most a body has had.
    most: f64,
    /// How many times [`BESIDE`] far a weak place adds round itself: 1 until a
    /// step brings the body no nearer.
    reach: usize,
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
            reach: 1,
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
            .zip(by_side(self.grid, &over, filtered, self.radius))
            .zip(averaged(self.grid, &lack, LACK_RADIUS))
            .zip(by_thickness(self.grid, filtered, self.radius))
            .zip(filtered)
            .map(|((((over, side), lack), thin), value)| {
                let share = about_the_surface(*value);
                let over = over?;
                let whole = gain * thin * (over + lack?);
                let aside = gain * thin * OWN_SIDE * (side.unwrap_or(over) - over);
                Some(
                    share
                        * (whole.clamp(-most_away, MOST_ADDED)
                            + aside.clamp(-most_away, most_away)),
                )
            })
            .collect()
    }

    /// Adds what a body lacks that has `has`: beside each place what the largest
    /// use there is off, as long as every body is nearer to its limits than the
    /// one before it. After one that is not: of a body that is too weak what the
    /// largest use within the reach is off, the largest of all being off by what
    /// the whole body is, and nothing where that is enough; else what the whole
    /// body has too much, everywhere.
    fn catch_up(&mut self, uses: &[Option<f64>], has: f64) {
        let part = |off: f64| CATCH_UP * off.clamp(-LARGEST_LACK, LARGEST_LACK);
        if has <= self.most + NEARER {
            let farthest = self.grid.cells.into_iter().max().unwrap_or(1).max(2);
            self.reach = (2 * self.reach).min(farthest);
        }
        let mut near = largest(self.grid, uses, BESIDE);
        if self.reach == 1 {
            for (lack, used) in self.lack.iter_mut().zip(near) {
                if let Some(used) = used {
                    *lack += part(used.max(1e-9).ln() + self.aim);
                }
            }
            return;
        }
        let short = self.aim - has;
        if short <= 0.0 {
            self.lack.iter_mut().for_each(|lack| *lack += part(short));
            return;
        }
        let Some(most) = uses.iter().flatten().copied().reduce(f64::max) else {
            return;
        };
        for _ in 1..self.reach {
            near = largest(self.grid, &near, BESIDE);
        }
        for (lack, used) in self.lack.iter_mut().zip(near) {
            if let Some(used) = used {
                let off = short + (used.max(1e-9) / most.max(1e-9)).ln();
                *lack += part(off.max(0.0));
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

/// The share of a step that a member's thickness at each voxel allows: its
/// volume over the surface it can move, in voxels, times [`A_VOXEL`], and all of
/// it where that is more. Both are sums over the filtered densities within
/// `radius` voxels, the surface of how steep they are: across a member they go up
/// and down once, whatever its thickness. The grid's own faces are no surface, as
/// nothing grows there.
fn by_thickness(grid: &VoxelGrid, filtered: &[f64], radius: f64) -> Vec<f64> {
    let steep: Vec<Option<f64>> = (0..filtered.len())
        .map(|cell| {
            let squares: f64 = beside(grid, cell)
                .map(|other| (filtered[other] - filtered[cell]).powi(2))
                .sum();
            Some((0.5 * squares).sqrt())
        })
        .collect();
    let full: Vec<Option<f64>> = filtered.iter().map(|value| Some(*value)).collect();
    averaged(grid, &full, radius)
        .into_iter()
        .zip(averaged(grid, &steep, radius))
        .map(|(volume, surface)| {
            let (volume, surface) = (volume.unwrap_or(0.0), surface.unwrap_or(0.0));
            if A_VOXEL * volume >= surface {
                1.0
            } else {
                A_VOXEL * volume / surface
            }
        })
        .collect()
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
pub(super) fn within(radius: f64) -> Vec<([isize; 3], f64)> {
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
pub(super) fn offset_from(grid: &VoxelGrid, at: [usize; 3], offset: [isize; 3]) -> Option<usize> {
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

/// Each value's mean with those within `radius` voxels on the same side of a
/// member: weighted also by how much the filtered densities rise the same way
/// there. None where there was none and where they do not rise.
fn by_side(
    grid: &VoxelGrid,
    values: &[Option<f64>],
    filtered: &[f64],
    radius: f64,
) -> Vec<Option<f64>> {
    let rises: Vec<[f64; 3]> = (0..filtered.len())
        .map(|cell| {
            let at = grid.cell_coords(cell);
            std::array::from_fn(|d| {
                let beside = |step: isize| {
                    let mut offset = [0; 3];
                    offset[d] = step;
                    filtered[offset_from(grid, at, offset).unwrap_or(cell)]
                };
                0.5 * (beside(1) - beside(-1))
            })
        })
        .collect();
    let offsets = within(radius);
    (0..values.len())
        .map(|cell| {
            values[cell]?;
            let at = grid.cell_coords(cell);
            let (mut sum, mut weights) = (0.0, 0.0);
            for (offset, weight) in &offsets {
                let Some(other) = offset_from(grid, at, *offset) else {
                    continue;
                };
                let Some(value) = values[other] else {
                    continue;
                };
                let along: f64 = (0..3).map(|d| rises[cell][d] * rises[other][d]).sum();
                sum += weight * along.max(0.0) * value;
                weights += weight * along.max(0.0);
            }
            (weights > 1e-12).then(|| sum / weights)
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
        let even = [Some(1.2); 9];
        let part = growth.step(&even, &filtered, [0.1, f64::INFINITY]);
        // Of what each one's thickness allows.
        let thin = by_thickness(&GRID, &filtered, 3.0);
        for (cell, share) in [(0, 1.0), (1, 0.0), (2, 0.5), (3, 0.5), (4, 0.0)] {
            let expected = share * thin[cell] * 1.2f64.ln();
            assert!((part[cell].unwrap() - expected).abs() < 1e-12, "{part:?}");
        }
    }

    #[test]
    fn a_thin_member_moves_towards_its_more_used_side() {
        // A member of the voxels 2 to 5, one side over the limit and the other
        // under it.
        let filtered = [0.0, 0.0, 0.3, 1.0, 1.0, 0.3, 0.0, 0.0, 0.0];
        let (high, low) = (1.2f64.ln(), 0.8f64.ln());
        let over: [Option<f64>; 9] =
            std::array::from_fn(|cell| Some(if cell < 4 { high } else { low }));
        // Each side's own mean, whatever the other has; the mean of all lies
        // between them.
        let side = by_side(&GRID, &over, &filtered, 3.0);
        let mean = averaged(&GRID, &over, 3.0);
        assert!((side[2].unwrap() - high).abs() < 1e-12, "{side:?}");
        assert!((side[5].unwrap() - low).abs() < 1e-12, "{side:?}");
        let mean = [mean[2].unwrap(), mean[5].unwrap()];
        assert!(low < mean[1] && mean[1] < mean[0] && mean[0] < high);
        // Nothing of its own where nothing rises.
        assert_eq!(by_side(&GRID, &over, &[1.0; 9], 3.0), [None; 9]);
        let step = |uses: &[Option<f64>; 9]| {
            let mut growth = Growth::new(&GRID, 3.0, 0.0);
            growth.step(uses, &filtered, [-0.1, f64::INFINITY])
        };
        // The share its thickness allows, by a member used a tenth too much.
        let thin = step(&[Some(0.1f64.exp()); 9])[2].unwrap() / 0.1;
        let uses = over.map(|over| over.map(f64::exp));
        let change = step(&uses);
        let aside = |off: f64| (thin * OWN_SIDE * off).clamp(-MOST_AWAY_SHORT, MOST_AWAY_SHORT);
        let expected = thin * mean[0] + aside(high - mean[0]);
        assert!((change[2].unwrap() - expected).abs() < 1e-12, "{change:?}");
        // The other side goes with it, no farther than a body that is too weak
        // may shrink, and as much again as it may on both sides.
        let expected = -MOST_AWAY_SHORT + aside(low - mean[1]);
        assert!(aside(low - mean[1]) < 0.0);
        assert!((change[5].unwrap() - expected).abs() < 1e-12, "{change:?}");
    }

    #[test]
    fn a_thin_member_takes_shorter_steps() {
        // Used a tenth too much, as the logarithm, everywhere.
        let uses = [Some(0.1f64.exp()); 9];
        let step = |filtered: [f64; 9]| -> Vec<f64> {
            let mut growth = Growth::new(&GRID, 3.0, 0.0);
            let change = growth.step(&uses, &filtered, [-0.1, f64::INFINITY]);
            change.into_iter().flatten().collect()
        };
        // At a thick member's surface the whole step, at one 2.6 voxels thick
        // less, on both its sides the same.
        let thick = step([0.3, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
        assert!((thick[0] - 0.1).abs() < 1e-12, "{thick:?}");
        let thin = step([0.0, 0.0, 0.3, 1.0, 1.0, 0.3, 0.0, 0.0, 0.0]);
        assert!((thin[2] - thin[5]).abs() < 1e-12, "{thin:?}");
        assert!((0.06..0.09).contains(&thin[2]), "{thin:?}");
        // One of less than half the thickness less again.
        let thinner = step([0.0, 0.0, 0.3, 0.7, 0.3, 0.0, 0.0, 0.0, 0.0]);
        assert!(thinner[2] < 0.95 * thin[2], "{thin:?} {thinner:?}");
        // The grid's own faces are no surface.
        assert_eq!(by_thickness(&GRID, &[1.0; 9], 3.0), [1.0; 9]);
        // Nor is there anything to be thin where nothing is.
        assert_eq!(by_thickness(&GRID, &[0.0; 9], 3.0), [1.0; 9]);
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
        // The next step brings it no nearer: twice as far round the weak place,
        // and as far still after one that does. Another that does not: twice as
        // far again. Never the whole member, whose other places are right.
        for (has, far) in [(-0.18, 2), (-0.1, 2), (-0.1, 4)] {
            let before = growth.lack.clone();
            growth.step(&uses, &[0.5; 9], [has, f64::INFINITY]);
            for (cell, (now, before)) in growth.lack.iter().zip(&before).enumerate() {
                let added = if cell <= far { -CATCH_UP * has } else { 0.0 };
                assert!((now - before - added).abs() < 1e-12, "{has}: voxel {cell}");
            }
        }
        // What it has too much goes everywhere.
        let before = growth.lack.clone();
        growth.step(&uses, &[0.5; 9], [0.1, f64::INFINITY]);
        for (now, before) in growth.lack.iter().zip(&before) {
            assert!((now - before + CATCH_UP * 0.1).abs() < 1e-12);
        }
    }

    #[test]
    fn a_member_weak_all_over_grows_all_over() {
        // As a bent one, whose voxels hardly differ: what each is off.
        let uses: Vec<Option<f64>> = (0..9).map(|i| Some(1.2 - 0.01 * f64::from(i))).collect();
        let mut growth = Growth::new(&GRID, 0.0, 0.0);
        let has = (1.0f64 / 1.2).ln();
        growth.step(&uses, &[0.5; 9], [has, f64::INFINITY]);
        growth.step(&uses, &[0.5; 9], [has, f64::INFINITY]);
        let lack = &growth.lack;
        assert!(lack.is_sorted_by(|a, b| a >= b), "{lack:?}");
        assert!((lack[0] - CATCH_UP * 1.2f64.ln()).abs() < 1e-12, "{lack:?}");
        // The last voxel's largest use within two is the seventh's, 1.14.
        assert!(
            (lack[8] - CATCH_UP * 1.14f64.ln()).abs() < 1e-12,
            "{lack:?}"
        );
    }
}
