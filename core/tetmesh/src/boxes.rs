// SPDX-License-Identifier: MIT
//! Boxes found by place, all listed at once (mitcad#7201).
//!
//! The passes that ask of many triangles what they meet list the others in
//! the cells of a uniform grid. A map of cells each with a list of its own is
//! filled by one thread, and slowly; here the cells share a table of buckets
//! in one array, which several threads work out the entries of. Two cells in
//! one bucket only add boxes to look at: every box is compared before it is
//! told.

use mitcad_vec3::Vec3;

/// The lowest and the highest corner of a box; [`NOWHERE`] overlaps none.
pub(crate) type Area = (Vec3, Vec3);

/// The box of nothing.
pub(crate) const NOWHERE: Area = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);

/// The boxes one task lists.
const LISTED: usize = 2048;

/// A box over more cells than this is looked at from everywhere.
const WIDE: f64 = 512.0;

/// Whether two boxes overlap (closed).
pub(crate) fn overlap(a: &Area, b: &Area) -> bool {
    (0..3).all(|k| a.0[k] <= b.1[k] && b.0[k] <= a.1[k])
}

/// The box that also holds `p`.
pub(crate) fn holding((lo, hi): Area, p: Vec3) -> Area {
    (
        [0, 1, 2].map(|k| lo[k].min(p[k])),
        [0, 1, 2].map(|k| hi[k].max(p[k])),
    )
}

/// The box round some points.
pub(crate) fn round(points: impl IntoIterator<Item = Vec3>) -> Area {
    points.into_iter().fold(NOWHERE, holding)
}

/// Boxes by the cells they overlap (see the module).
pub(crate) struct Boxes {
    boxes: Vec<Area>,
    cell: f64,
    /// Where each bucket's boxes begin in `listed`, and the end of the last.
    from: Vec<u32>,
    listed: Vec<u32>,
    wide: Vec<u32>,
}

/// The bucket of a cell in a table as large as can be.
fn bucket([x, y, z]: [i64; 3]) -> u32 {
    let mix = |h: u64, x: i64| (h.rotate_left(23) ^ x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (mix(mix(mix(0, x), y), z) >> 32) as u32
}

impl Boxes {
    /// `boxes` by the cells of a grid as wide as they are in the mean.
    pub fn new(boxes: Vec<Area>) -> Self {
        let (mut total, mut count) = (0.0, 0usize);
        for (lo, hi) in &boxes {
            let side = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
            if side > 0.0 && side.is_finite() {
                total += side;
                count += 1;
            }
        }
        let mean = total / count.max(1) as f64;
        let mut out = Self {
            boxes,
            cell: if mean > 0.0 && mean.is_finite() {
                mean
            } else {
                1.0
            },
            from: Vec::new(),
            listed: Vec::new(),
            wide: Vec::new(),
        };
        out.list();
        out
    }

    /// Fills the table.
    fn list(&mut self) {
        let blocks = self.boxes.len().div_ceil(LISTED);
        // Each block's entries: a bucket and the box in it.
        let entries = fieldcraft_parallel::map(blocks, |block| {
            let (mut listed, mut wide) = (Vec::new(), Vec::new());
            let first = block * LISTED;
            for i in first..self.boxes.len().min(first + LISTED) {
                let area = &self.boxes[i];
                if !overlap(area, area) {
                    continue;
                }
                match self.cells(area) {
                    Some(cells) => {
                        each(&cells, |cell| {
                            listed.push((bucket(cell), i as u32));
                            false
                        });
                    }
                    None => wide.push(i as u32),
                }
            }
            (listed, wide)
        });
        let count: usize = entries.iter().map(|(listed, _)| listed.len()).sum();
        let buckets = count.next_power_of_two();
        let mask = (buckets - 1) as u32;
        let mut from = vec![0u32; buckets + 1];
        for (listed, wide) in &entries {
            self.wide.extend(wide);
            for (bucket, _) in listed {
                from[(bucket & mask) as usize + 1] += 1;
            }
        }
        for b in 1..from.len() {
            from[b] += from[b - 1];
        }
        let mut next = from.clone();
        let mut all = vec![0; count];
        for (bucket, i) in entries.into_iter().flat_map(|(listed, _)| listed) {
            let at = &mut next[(bucket & mask) as usize];
            all[*at as usize] = i;
            *at += 1;
        }
        self.from = from;
        self.listed = all;
    }

    /// The cell a coordinate lies in along its axis.
    fn along(&self, x: f64) -> i64 {
        (x / self.cell).floor() as i64
    }

    /// The first and the last cell a box overlaps along each axis; none for
    /// more than [`WIDE`] cells, or a box without an end.
    fn cells(&self, (lo, hi): &Area) -> Option<([i64; 3], [i64; 3])> {
        let count: f64 = (0..3)
            .map(|k| (hi[k] / self.cell).floor() - (lo[k] / self.cell).floor() + 1.0)
            .product();
        (count <= WIDE).then(|| (lo.map(|x| self.along(x)), hi.map(|x| self.along(x))))
    }

    /// Whether `test` holds for a box that overlaps `area`.
    pub fn any(&self, area: &Area, mut test: impl FnMut(usize) -> bool) -> bool {
        let mut look = |i: u32| {
            let i = i as usize;
            overlap(area, &self.boxes[i]) && test(i)
        };
        let Some(cells) = self.cells(area) else {
            return (0..self.boxes.len() as u32).any(look);
        };
        if self.wide.iter().any(|&i| look(i)) {
            return true;
        }
        let mask = self.from.len() - 2;
        each(&cells, |cell| {
            let b = bucket(cell) as usize & mask;
            let listed = &self.listed[self.from[b] as usize..self.from[b + 1] as usize];
            // Two cells of a box in one bucket list it twice, one after the
            // other.
            let mut last = u32::MAX;
            listed.iter().any(|&i| {
                if std::mem::replace(&mut last, i) == i {
                    return false;
                }
                // A box in several of the cells is told in the first only.
                let lo = &self.boxes[i as usize].0;
                let first = [0, 1, 2].map(|k| self.along(area.0[k].max(lo[k])));
                first == cell && look(i)
            })
        })
    }
}

/// Whether `test` holds for a cell from the first to the last.
fn each(&(lo, hi): &([i64; 3], [i64; 3]), mut test: impl FnMut([i64; 3]) -> bool) -> bool {
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                if test([x, y, z]) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every box that overlaps an area is told once and no other: small ones
    /// and one across all of them, for small areas and one as wide.
    #[test]
    fn the_boxes_told_are_those_that_overlap() {
        let mut seed = 9u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let mut area = |side: f64| {
            let lo = [0; 3].map(|_| 20.0 * next() - 10.0);
            (lo, lo.map(|x| x + side * next()))
        };
        let mut all: Vec<Area> = (0..5000).map(|_| area(1.0)).collect();
        all[17] = ([-10.0; 3], [11.0; 3]);
        all[18] = NOWHERE;
        let boxes = Boxes::new(all.clone());
        assert_eq!(boxes.wide, [17]);
        for i in 0..300 {
            let area = area(if i == 0 { 40.0 } else { 1.5 });
            let mut told = Vec::new();
            assert!(!boxes.any(&area, |i| {
                told.push(i);
                false
            }));
            told.sort_unstable();
            let meet: Vec<usize> = (0..all.len())
                .filter(|&i| overlap(&area, &all[i]))
                .collect();
            assert_eq!(told, meet);
        }
    }
}
