// SPDX-License-Identifier: MIT
//! Square tiles of a height map's nodes, some of them marked: where a stock
//! changed, so that a frame of Simulate looks at what the tool touched and
//! not at the whole stock (docs/cam.md "Simulation playback").

use std::ops::Range;

use super::Grid;

/// The nodes along a tile's side.
pub const SIDE: usize = 32;

/// The tiles of a grid, row by row, and which are marked.
#[derive(Clone, Debug, PartialEq)]
pub struct Tiles {
    nx: usize,
    ny: usize,
    across: usize,
    marked: Vec<bool>,
    count: usize,
}

impl Tiles {
    /// None marked.
    pub fn none(grid: &Grid) -> Tiles {
        let across = grid.nx.div_ceil(SIDE);
        Tiles {
            nx: grid.nx,
            ny: grid.ny,
            across,
            marked: vec![false; across * grid.ny.div_ceil(SIDE)],
            count: 0,
        }
    }

    /// All marked.
    pub fn all(grid: &Grid) -> Tiles {
        let mut tiles = Tiles::none(grid);
        tiles.mark_all();
        tiles
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// How many are marked, and how many there are.
    pub fn count(&self) -> (usize, usize) {
        (self.count, self.marked.len())
    }

    pub fn clear(&mut self) {
        if self.count > 0 {
            self.marked.fill(false);
            self.count = 0;
        }
    }

    pub fn mark_all(&mut self) {
        self.marked.fill(true);
        self.count = self.marked.len();
    }

    fn mark_tile(&mut self, tile: usize) {
        if !self.marked[tile] {
            self.marked[tile] = true;
            self.count += 1;
        }
    }

    /// Marks the tiles of the nodes `[i0, i1, j0, j1]` (both ends
    /// included).
    pub fn mark_nodes(&mut self, [i0, i1, j0, j1]: [usize; 4]) {
        if self.marked.is_empty() || i0 >= self.nx || j0 >= self.ny {
            return;
        }
        for b in j0 / SIDE..=j1.min(self.ny - 1) / SIDE {
            for a in i0 / SIDE..=i1.min(self.nx - 1) / SIDE {
                self.mark_tile(b * self.across + a);
            }
        }
    }

    /// Marks those marked in `other` (of the same grid).
    pub fn mark(&mut self, other: &Tiles) {
        if other.count == 0 {
            return;
        }
        for tile in 0..self.marked.len().min(other.marked.len()) {
            if other.marked[tile] {
                self.mark_tile(tile);
            }
        }
    }

    /// The marked tiles.
    pub fn marked(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.marked.len()).filter(|&t| self.marked[t])
    }

    /// The nodes of a tile, a stretch for each of its rows.
    pub fn rows(&self, tile: usize) -> impl Iterator<Item = Range<usize>> + use<> {
        let nx = self.nx;
        let (i0, j0) = ((tile % self.across) * SIDE, (tile / self.across) * SIDE);
        let i1 = (i0 + SIDE).min(nx);
        (j0..(j0 + SIDE).min(self.ny)).map(move |j| j * nx + i0..j * nx + i1)
    }

    /// The marked tiles' nodes in the nodes' order, tiles side by side in
    /// one stretch.
    pub fn stretches(&self) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        if self.count == 0 {
            return out;
        }
        if self.count == self.marked.len() {
            out.push(0..self.nx * self.ny);
            return out;
        }
        let mut across: Vec<Range<usize>> = Vec::new();
        for (b, band) in self.marked.chunks(self.across).enumerate() {
            across.clear();
            for (a, _) in band.iter().enumerate().filter(|(_, m)| **m) {
                let (i0, i1) = (a * SIDE, ((a + 1) * SIDE).min(self.nx));
                match across.last_mut() {
                    Some(last) if last.end == i0 => last.end = i1,
                    _ => across.push(i0..i1),
                }
            }
            if across.is_empty() {
                continue;
            }
            for j in b * SIDE..((b + 1) * SIDE).min(self.ny) {
                for r in &across {
                    let (from, to) = (j * self.nx + r.start, j * self.nx + r.end);
                    match out.last_mut() {
                        Some(last) if last.end == from => last.end = to,
                        _ => out.push(from..to),
                    }
                }
            }
        }
        out
    }
}

/// Changes as runs over the nodes in their order: pairs of a value and how
/// many nodes in a row have it, or `0` and minus how many are unchanged.
#[derive(Clone, Debug, Default)]
pub struct ChangeRuns {
    out: Vec<i64>,
    nodes: usize,
}

impl ChangeRuns {
    /// The next `n` nodes are unchanged.
    pub fn same(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        self.nodes += n;
        match self.out.last_mut() {
            Some(last) if *last < 0 => *last -= n as i64,
            _ => self.out.extend([0, -(n as i64)]),
        }
    }

    /// The nodes up to `node` are unchanged.
    pub fn same_to(&mut self, node: usize) {
        self.same(node.saturating_sub(self.nodes));
    }

    /// The next node is `value` now.
    pub fn value(&mut self, value: i64) {
        self.nodes += 1;
        let n = self.out.len();
        if n >= 2 && self.out[n - 2] == value && self.out[n - 1] > 0 {
            self.out[n - 1] += 1;
        } else {
            self.out.extend([value, 1]);
        }
    }

    pub fn finish(mut self, nodes: usize) -> Vec<i64> {
        self.same_to(nodes);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(nx: usize, ny: usize) -> Grid {
        Grid {
            origin: [0.0, 0.0],
            step: [1.0, 1.0],
            nx,
            ny,
        }
    }

    #[test]
    fn the_stretches_are_the_marked_tiles_nodes_in_order() {
        let g = grid(100, 70);
        let mut tiles = Tiles::none(&g);
        assert!(tiles.is_empty() && tiles.stretches().is_empty());
        tiles.mark_nodes([30, 33, 5, 5]);
        tiles.mark_nodes([99, 400, 69, 400]);
        assert_eq!(tiles.count(), (3, 12));
        let of_stretches: Vec<usize> = tiles.stretches().into_iter().flatten().collect();
        let mut of_tiles: Vec<usize> = tiles
            .marked()
            .flat_map(|t| tiles.rows(t).flatten())
            .collect();
        of_tiles.sort_unstable();
        assert_eq!(of_stretches, of_tiles);
        assert!(of_stretches.contains(&(5 * 100 + 30)) && of_stretches.contains(&(69 * 100 + 99)));
        assert_eq!(Tiles::all(&g).stretches(), vec![0..7000]);
        let mut both = Tiles::none(&g);
        both.mark(&tiles);
        assert_eq!(both, tiles);
        both.clear();
        assert!(both.is_empty());
    }

    #[test]
    fn change_runs_join_what_is_alike() {
        let mut runs = ChangeRuns::default();
        runs.same_to(3);
        runs.same(2);
        for v in [7, 7, 0, 0, 7] {
            runs.value(v);
        }
        assert_eq!(runs.finish(12), vec![0, -5, 7, 2, 0, 2, 7, 1, 0, -2]);
    }
}
