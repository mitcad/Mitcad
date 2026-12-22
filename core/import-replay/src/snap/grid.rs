// SPDX-License-Identifier: MIT
//! A grid of a sketch's curves by their boxes, for the snap's check that
//! the regions stay and for the touches of the curves the file's numbers
//! hold (`sketch/touches.rs`; mitcad#5880).
//!
//! The check looked at every curve of the sketch for each curve a snap
//! moves, twice: a sketch of about 4900 linked curves on a face with as
//! many edges took 33 to 39 s of its snap in that check alone. The grid
//! gives the curves whose box may come near a box; the check's own test of
//! the boxes and of the curves' contacts is unchanged, so what it finds is
//! the same.
//!
//! A curve is entered in every cell its box covers, as stored and wherever
//! a snap tried to move it; it is never taken out. A cell then lists more
//! curves than lie there now, never fewer, as long as every box a curve
//! has had is entered before a query that should find it there.

use std::collections::HashMap;

type P = [f64; 2];

/// Cells a box may cover before its curve is listed for every query
/// instead (a long line across the sketch, a circle around it).
const MOST_CELLS: i64 = 4096;

pub(crate) struct Grid {
    /// The cells' origin and side (mm).
    origin: P,
    side: f64,
    /// The curves entered in each cell, by entity index.
    cells: HashMap<(i64, i64), Vec<usize>>,
    /// The cells each curve is entered in (low x, low y, high x, high y),
    /// by entity index; None for a curve not entered in cells.
    entered: Vec<Option<[i64; 4]>>,
    /// The curves every query lists: boxes over too many cells, or not
    /// finite.
    everywhere: Vec<usize>,
    in_everywhere: Vec<bool>,
    /// The cells any curve is entered in (low x, low y, high x, high y).
    span: Option<[i64; 4]>,
}

impl Grid {
    /// A grid for `count` entities, of cells sized for the boxes `boxes`
    /// (entity index and box): about as many cells across the boxes as
    /// there are boxes. The boxes are entered.
    pub(crate) fn new(count: usize, boxes: &[(usize, (P, P))]) -> Self {
        let finite = |b: &(P, P)| b.0.iter().chain(b.1.iter()).all(|v| v.is_finite());
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for (_, (lo, hi)) in boxes.iter().filter(|(_, b)| finite(b)) {
            low = [low[0].min(lo[0]), low[1].min(lo[1])];
            high = [high[0].max(hi[0]), high[1].max(hi[1])];
        }
        let extent = (high[0] - low[0]).max(high[1] - low[1]);
        let across = (boxes.len() as f64).sqrt().max(1.0);
        let side = if extent.is_finite() && extent > 0.0 {
            extent / across
        } else {
            1.0
        };
        let origin = if low[0].is_finite() && low[1].is_finite() {
            low
        } else {
            [0.0, 0.0]
        };
        let mut grid = Grid {
            origin,
            side,
            cells: HashMap::new(),
            entered: vec![None; count],
            everywhere: Vec::new(),
            in_everywhere: vec![false; count],
            span: None,
        };
        for (i, b) in boxes {
            grid.enter(*i, *b);
        }
        grid
    }

    /// The cells the box (`lo`, `hi`) covers; None where it is not finite.
    fn cells_of(&self, lo: P, hi: P) -> Option<[i64; 4]> {
        let cell = |v: f64, k: usize| -> Option<i64> {
            let c = ((v - self.origin[k]) / self.side).floor();
            // Far beyond any sketch: listed everywhere instead.
            (c.is_finite() && c.abs() < 1e15).then_some(c as i64)
        };
        Some([
            cell(lo[0], 0)?,
            cell(lo[1], 1)?,
            cell(hi[0], 0)?,
            cell(hi[1], 1)?,
        ])
    }

    /// Enters curve `i` in the cells its box (`lo`, `hi`) covers (those it
    /// is not entered in yet).
    pub(crate) fn enter(&mut self, i: usize, (lo, hi): (P, P)) {
        if self.in_everywhere[i] {
            return;
        }
        let Some(new) = self.cells_of(lo, hi) else {
            self.everywhere.push(i);
            self.in_everywhere[i] = true;
            return;
        };
        let old = self.entered[i];
        if let Some(o) = old
            && o[0] <= new[0]
            && o[1] <= new[1]
            && o[2] >= new[2]
            && o[3] >= new[3]
        {
            return;
        }
        // The cells of both, so that what the curve is entered in stays one
        // rectangle.
        let all = match old {
            Some(o) => [
                o[0].min(new[0]),
                o[1].min(new[1]),
                o[2].max(new[2]),
                o[3].max(new[3]),
            ],
            None => new,
        };
        let width = all[2] - all[0] + 1;
        let height = all[3] - all[1] + 1;
        if width.saturating_mul(height) > MOST_CELLS {
            self.everywhere.push(i);
            self.in_everywhere[i] = true;
            return;
        }
        for x in all[0]..=all[2] {
            for y in all[1]..=all[3] {
                let inside = old.is_some_and(|o| o[0] <= x && x <= o[2] && o[1] <= y && y <= o[3]);
                if !inside {
                    self.cells.entry((x, y)).or_default().push(i);
                }
            }
        }
        self.entered[i] = Some(all);
        self.span = Some(match self.span {
            Some(s) => [
                s[0].min(all[0]),
                s[1].min(all[1]),
                s[2].max(all[2]),
                s[3].max(all[3]),
            ],
            None => all,
        });
    }

    /// The curves entered in a cell the box (`lo`, `hi`) grown by `pad`
    /// covers, and those listed everywhere, by entity index in ascending
    /// order, each once; every curve entered when the box is not finite.
    pub(crate) fn near(&self, lo: P, hi: P, pad: f64) -> Vec<usize> {
        let mut out: Vec<usize> = self.everywhere.clone();
        let mut take = |list: &[usize]| out.extend_from_slice(list);
        match (
            self.cells_of([lo[0] - pad, lo[1] - pad], [hi[0] + pad, hi[1] + pad]),
            self.span,
        ) {
            (Some(q), Some(s)) => {
                let (x0, y0) = (q[0].max(s[0]), q[1].max(s[1]));
                let (x1, y1) = (q[2].min(s[2]), q[3].min(s[3]));
                if x0 <= x1 && y0 <= y1 {
                    let count = (x1 - x0 + 1).saturating_mul(y1 - y0 + 1);
                    if usize::try_from(count).is_ok_and(|n| n <= self.cells.len()) {
                        for x in x0..=x1 {
                            for y in y0..=y1 {
                                if let Some(list) = self.cells.get(&(x, y)) {
                                    take(list);
                                }
                            }
                        }
                    } else {
                        // Fewer cells hold curves than the box covers.
                        for (&(x, y), list) in &self.cells {
                            if x0 <= x && x <= x1 && y0 <= y && y <= y1 {
                                take(list);
                            }
                        }
                    }
                }
            }
            (None, _) => {
                for list in self.cells.values() {
                    take(list);
                }
            }
            (Some(_), None) => {}
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(lo: P, hi: P) -> (P, P) {
        (lo, hi)
    }

    #[test]
    fn a_query_lists_the_curves_near_its_box_once() {
        let boxes: Vec<(usize, (P, P))> = (0..100)
            .map(|k| {
                let x = (k % 10) as f64 * 10.0;
                let y = (k / 10) as f64 * 10.0;
                (k, boxed([x, y], [x + 1.0, y + 1.0]))
            })
            .collect();
        let grid = Grid::new(100, &boxes);
        assert_eq!(grid.near([0.0, 0.0], [1.0, 1.0], 0.5), vec![0]);
        assert_eq!(grid.near([10.5, 0.0], [10.6, 0.5], 0.1), vec![1]);
        // A box over the corners of four cells (9.1 mm across): their
        // curves are listed, of which only the last meets the box.
        let mut found = grid.near([9.0, 9.0], [12.0, 12.0], 0.0);
        assert_eq!(found, vec![0, 1, 10, 11]);
        found.retain(|i| {
            let (lo, hi) = boxes[*i].1;
            !(hi[0] < 9.0 || lo[0] > 12.0 || hi[1] < 9.0 || lo[1] > 12.0)
        });
        assert_eq!(found, vec![11]);
        // Only a few cells' curves where no curve is.
        assert!(grid.near([4.0, 4.0], [5.0, 5.0], 0.1).len() <= 4);
    }

    #[test]
    fn a_curve_moved_is_found_where_it_went_and_where_it_was() {
        let boxes: Vec<(usize, (P, P))> = (0..16)
            .map(|k| {
                let x = (k % 4) as f64 * 10.0;
                let y = (k / 4) as f64 * 10.0;
                (k, boxed([x, y], [x + 1.0, y + 1.0]))
            })
            .collect();
        let mut grid = Grid::new(16, &boxes);
        assert!(!grid.near([25.0, 25.0], [26.0, 26.0], 0.1).contains(&0));
        grid.enter(0, ([25.0, 25.0], [26.0, 26.0]));
        assert!(grid.near([25.0, 25.0], [26.0, 26.0], 0.1).contains(&0));
        assert!(grid.near([0.0, 0.0], [1.0, 1.0], 0.1).contains(&0));
    }

    #[test]
    fn a_box_over_the_whole_grid_or_not_finite_is_listed_everywhere() {
        let mut boxes: Vec<(usize, (P, P))> = (0..10_000)
            .map(|k| {
                let x = (k % 100) as f64;
                let y = (k / 100) as f64;
                (k, boxed([x, y], [x + 0.5, y + 0.5]))
            })
            .collect();
        boxes.push((10_000, boxed([0.0, 0.0], [100.0, 100.0])));
        boxes.push((10_001, boxed([f64::NAN, 0.0], [1.0, 1.0])));
        let grid = Grid::new(10_002, &boxes);
        let near = grid.near([50.2, 50.2], [50.3, 50.3], 0.0);
        assert!(near.contains(&10_000));
        assert!(near.contains(&10_001));
        assert!(near.contains(&5050));
        assert!(near.len() < 20);
        // A query box that is not finite lists every curve.
        assert_eq!(grid.near([f64::NAN, 0.0], [1.0, 1.0], 0.0).len(), 10_002);
    }
}
