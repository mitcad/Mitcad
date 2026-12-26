// SPDX-License-Identifier: MIT
//! The lattice: 27 directions to a cell's neighbours and itself (D3Q27),
//! their weights, and where a cell's populations are kept in one copy of
//! the data.
//!
//! Direction `i` is `(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1)`; the opposite of
//! `i` is `26 - i` and 13 is the cell itself, so the directions above 13
//! never point down.
//!
//! **One copy.** A step takes from each cell's neighbours what streams to
//! it, collides, and stores the result. Two copies of the data are not
//! needed when a cell stores into the very places it read (the idea is
//! reviewed in Lehmann, "Esoteric Pull and Esoteric Push", Computation 10,
//! 2022, 92; the places below are worked out here from that condition).
//! After an even number of steps the population leaving `x` along `i` lies
//! at `S_i[x]` for `i > 13` and, already carried on, at `S_i[x + c_i]` for
//! `i < 13`; a cell then reads and stores at `S_i[x - c_i]` (`i > 13`) and
//! `S_i[x]` (`i < 13`). After an odd number the arrays of opposite
//! directions have changed places. No two cells share a place, so they can
//! be stepped in any order and at once, and each array is touched by a run
//! of planes in one contiguous range.

// The small functions below are read for every direction of every cell from
// other modules; without `#[inline]` they stay calls in a build without
// link-time optimisation (the dev profile).

/// The directions.
pub const Q: usize = 27;

/// Direction `i` as steps along X, Y and Z.
#[inline]
pub const fn direction(i: usize) -> [i32; 3] {
    [
        (i % 3) as i32 - 1,
        (i / 3 % 3) as i32 - 1,
        (i / 9) as i32 - 1,
    ]
}

/// The direction of steps along X, Y and Z.
pub const fn index_of(c: [i32; 3]) -> usize {
    ((c[0] + 1) + 3 * (c[1] + 1) + 9 * (c[2] + 1)) as usize
}

/// The opposite direction.
#[inline]
pub const fn opposite(i: usize) -> usize {
    26 - i
}

/// The weight of a direction (8/27, 2/27, 1/54, 1/216 by its length).
pub const fn weight(i: usize) -> f64 {
    let c = direction(i);
    match c[0] * c[0] + c[1] * c[1] + c[2] * c[2] {
        0 => 8.0 / 27.0,
        1 => 2.0 / 27.0,
        2 => 1.0 / 54.0,
        _ => 1.0 / 216.0,
    }
}

/// Every weight in single precision.
pub const WEIGHTS: [f32; Q] = {
    let mut w = [0.0; Q];
    let mut i = 0;
    while i < Q {
        w[i] = weight(i) as f32;
        i += 1;
    }
    w
};

/// The equilibrium of density `1 + drho` and velocity `u` less the weight
/// (the boundaries' and the first state's populations): the product of the
/// three axes' own, which the cumulant collision leaves as it is. The usual
/// form to second order in the velocity it would change by the velocity's
/// cube.
pub fn equilibrium(i: usize, drho: f64, u: [f64; 3]) -> f64 {
    let c = direction(i);
    let share: f64 = (0..3)
        .map(|d| match c[d] {
            0 => 2.0 / 3.0 - u[d] * u[d],
            along => 1.0 / 6.0 + 0.5 * (f64::from(along) * u[d] + u[d] * u[d]),
        })
        .product();
    (1.0 + drho) * share - weight(i)
}

/// Where the populations of a grid of `cells` lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    pub cells: [usize; 3],
    offsets: [isize; Q],
}

impl Places {
    pub fn new(cells: [usize; 3]) -> Self {
        let offsets = std::array::from_fn(|i| {
            let c = direction(i);
            c[0] as isize + cells[0] as isize * (c[1] as isize + cells[1] as isize * c[2] as isize)
        });
        Self { cells, offsets }
    }

    /// The number of cells.
    #[inline]
    pub fn count(&self) -> usize {
        self.cells[0] * self.cells[1] * self.cells[2]
    }

    /// The index of a cell.
    pub fn index(&self, [x, y, z]: [usize; 3]) -> usize {
        x + self.cells[0] * (y + self.cells[1] * z)
    }

    /// The place along the axes of the cell of an index.
    pub fn coords(&self, index: usize) -> [usize; 3] {
        let [nx, ny, _] = self.cells;
        [index % nx, index / nx % ny, index / (nx * ny)]
    }

    /// The index of the neighbour of `x` along `i`.
    #[inline]
    pub fn neighbour(&self, x: usize, i: usize) -> usize {
        x.wrapping_add_signed(self.offsets[i])
    }

    /// Where the population that arrives at a cell along `i` is read, and
    /// the one leaving along the opposite direction is stored: the array
    /// and the place's offset from the cell.
    #[inline]
    pub fn arriving(&self, odd: bool, i: usize) -> (usize, isize) {
        let array = if odd { opposite(i) } else { i };
        let offset = if i > 13 { -self.offsets[i] } else { 0 };
        (array, offset)
    }

    /// Where the population that left a cell along `i` at its last collision
    /// lies: the array and the place's offset from the cell.
    #[inline]
    pub fn left(&self, odd: bool, i: usize) -> (usize, isize) {
        let array = if odd { opposite(i) } else { i };
        let offset = if i < 13 { self.offsets[i] } else { 0 };
        (array, offset)
    }

    /// The place of the population leaving `x` along `i` after its last
    /// collision.
    #[inline]
    pub fn leaving(&self, odd: bool, x: usize, i: usize) -> usize {
        let (array, offset) = self.left(odd, i);
        array * self.count() + x.wrapping_add_signed(offset)
    }

    /// [`Places::leaving`] for every direction at once: the place for cell
    /// `x` is the direction's number here and `x`, added wrapping.
    pub fn leaving_from(&self, odd: bool) -> [usize; Q] {
        std::array::from_fn(|i| {
            let array = if odd { opposite(i) } else { i };
            let offset = if i < 13 { self.offsets[i] } else { 0 };
            (array * self.count()).wrapping_add_signed(offset)
        })
    }

    /// [`Self::leaving`] of every direction, to be added to the cell
    /// (`wrapping_add`: a direction that points down is less than nothing).
    pub fn leaves(&self, odd: bool) -> [usize; Q] {
        std::array::from_fn(|i| {
            let array = if odd { opposite(i) } else { i };
            let offset = if i < 13 { self.offsets[i] } else { 0 };
            (array * self.count()).wrapping_add_signed(offset)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weights_have_the_lattices_moments() {
        let sum = |f: &dyn Fn([f64; 3]) -> f64| -> f64 {
            (0..Q)
                .map(|i| weight(i) * f(direction(i).map(f64::from)))
                .sum()
        };
        assert!((sum(&|_| 1.0) - 1.0).abs() < 1e-15);
        assert!((sum(&|c| c[0] * c[0]) - 1.0 / 3.0).abs() < 1e-15);
        assert!((sum(&|c| c[0] * c[0] * c[1] * c[1]) - 1.0 / 9.0).abs() < 1e-15);
        for i in 0..Q {
            assert_eq!(index_of(direction(i)), i);
            assert_eq!(direction(opposite(i)), direction(i).map(|c| -c));
        }
    }

    /// The equilibrium's density, momentum and higher moments are those of a
    /// gas that moves as a whole.
    #[test]
    fn the_equilibrium_has_its_flows_moments() {
        let (drho, u) = (0.01, [0.05, 0.01, -0.02]);
        let sum = |f: &dyn Fn([f64; 3]) -> f64| -> f64 {
            (0..Q)
                .map(|i| (equilibrium(i, drho, u) + weight(i)) * f(direction(i).map(f64::from)))
                .sum::<f64>()
                / (1.0 + drho)
        };
        assert!((sum(&|_| 1.0) - 1.0).abs() < 1e-14);
        for d in 0..3 {
            assert!((sum(&|c| c[d]) - u[d]).abs() < 1e-14);
            assert!((sum(&|c| c[d] * c[d]) - 1.0 / 3.0 - u[d] * u[d]).abs() < 1e-14);
        }
        assert!((sum(&|c| c[0] * c[1] * c[2]) - u[0] * u[1] * u[2]).abs() < 1e-14);
    }

    /// What leaves a cell arrives at its neighbour after either parity, a
    /// cell stores exactly where it reads, and no two cells share a place.
    #[test]
    fn one_copy_carries_every_population() {
        let places = Places::new([5, 6, 7]);
        let n = places.count();
        for odd in [false, true] {
            let mut taken = vec![false; n * Q];
            let from_cell = places.leaving_from(odd);
            let leaves = places.leaves(odd);
            for z in 1..6 {
                for y in 1..5 {
                    for x in 1..4 {
                        let c = places.index([x, y, z]);
                        let mut read = Vec::new();
                        let mut stored = Vec::new();
                        for i in 0..Q {
                            let (array, offset) = places.arriving(odd, i);
                            let place = array * n + c.wrapping_add_signed(offset);
                            read.push(place);
                            assert!(!std::mem::replace(&mut taken[place], true));
                            // What leaves the upwind neighbour along i.
                            let from = places.neighbour(c, opposite(i));
                            assert_eq!(place, places.leaving(odd, from, i));
                            assert_eq!(place, from_cell[i].wrapping_add(from));
                            assert_eq!(place, leaves[i].wrapping_add(from));
                            stored.push(places.leaving(!odd, c, i));
                        }
                        read.sort_unstable();
                        stored.sort_unstable();
                        assert_eq!(read, stored);
                    }
                }
            }
        }
    }
}
