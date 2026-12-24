//! Point location between a face's tessellation and its flattening: which flat triangle holds a
//! point of the parameter plane (to lift it back to the face), and which boundary edge of the
//! tessellation a boundary node lies on (to put it in the parameter plane).
//!
//! Both use a uniform grid of buckets over the bounding box (Ericson, *Real-Time Collision
//! Detection*, Morgan Kaufmann 2005, §7.1), filled and searched in index order so the answer does
//! not depend on anything but the input. These are measures, not meshing decisions: the choices
//! they feed are checked afterwards with the exact predicates.

use crate::vec3::{P, dot, sub};
use crate::{Error, Result};

/// Items per bucket, on average.
const PER_BUCKET: f64 = 2.0;
/// The most buckets along one axis.
const MAX_SIDE: usize = 1024;
/// The most bucket entries of one grid (an item is entered in every bucket its box touches, so
/// long thin boxes can need many): a limit on work and memory, reported as [`Error::Limit`].
const MAX_ENTRIES: usize = 1 << 25;

/// A uniform grid of buckets holding item indices by bounding box.
pub(crate) struct Grid<const D: usize> {
    lo: [f64; D],
    cell: [f64; D],
    side: [usize; D],
    start: Vec<usize>,
    items: Vec<u32>,
}

impl<const D: usize> Grid<D> {
    /// A grid over the boxes `boxes[k] = (lo, hi)`.
    pub(crate) fn new(boxes: &[([f64; D], [f64; D])]) -> Result<Grid<D>> {
        let mut lo = [f64::INFINITY; D];
        let mut hi = [f64::NEG_INFINITY; D];
        for (a, b) in boxes {
            for k in 0..D {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        if boxes.is_empty() {
            lo = [0.0; D];
            hi = [1.0; D];
        }
        let extent: [f64; D] = std::array::from_fn(|k| (hi[k] - lo[k]).max(f64::MIN_POSITIVE));
        let longest = extent.iter().fold(0.0_f64, |m, &e| m.max(e));
        let target = (boxes.len() as f64 / PER_BUCKET).max(1.0);
        // Cubic (square) cells, about `target` of them over the box.
        let volume: f64 = extent.iter().map(|e| e.max(longest * 1e-9)).product(); // unit-factors: a relative floor, not a conversion
        let edge = libm::pow(volume / target, 1.0 / D as f64).max(longest / MAX_SIDE as f64);
        let side: [usize; D] = std::array::from_fn(|k| ((extent[k] / edge).ceil() as usize).clamp(1, MAX_SIDE));
        let cell: [f64; D] = std::array::from_fn(|k| extent[k] / side[k] as f64);
        let count = side.iter().product::<usize>();
        let mut grid = Grid { lo, cell, side, start: Vec::new(), items: Vec::new() };
        // The entries, counted from each box's index range before anything is allocated.
        let mut entries = 0usize;
        for (a, b) in boxes {
            let cells = (0..D).map(|k| grid.index(b[k], k).saturating_sub(grid.index(a[k], k)) + 1).fold(1usize, usize::saturating_mul);
            entries = entries.saturating_add(cells);
            if entries > MAX_ENTRIES {
                return Err(Error::Limit(format!(
                    "the face's tessellation needs more than {MAX_ENTRIES} search-grid entries (very long thin triangles); a finer tessellation tolerance may help"
                )));
            }
        }
        grid.start = vec![0; count + 1];
        // Two passes: count, then fill.
        let mut counts = vec![0usize; count];
        for (a, b) in boxes {
            grid.visit(*a, *b, &mut |c| counts[c] += 1);
        }
        let mut s = 0usize;
        for (k, n) in counts.iter().enumerate() {
            grid.start[k] = s;
            s += n;
        }
        grid.start[count] = s;
        grid.items = vec![0; s];
        let mut fill = grid.start.clone();
        let mut cells = Vec::new();
        for (i, (a, b)) in boxes.iter().enumerate() {
            cells.clear();
            grid.visit(*a, *b, &mut |c| cells.push(c));
            for &c in &cells {
                grid.items[fill[c]] = i as u32;
                fill[c] += 1;
            }
        }
        Ok(grid)
    }

    fn index(&self, x: f64, k: usize) -> usize {
        let t = ((x - self.lo[k]) / self.cell[k]).floor();
        if t.is_finite() { (t.max(0.0) as usize).min(self.side[k] - 1) } else { 0 }
    }

    /// Every cell the box `[a, b]` touches, in row-major order.
    fn visit(&self, a: [f64; D], b: [f64; D], f: &mut dyn FnMut(usize)) {
        let from: [usize; D] = std::array::from_fn(|k| self.index(a[k], k));
        let to: [usize; D] = std::array::from_fn(|k| self.index(b[k], k));
        let mut c = from;
        loop {
            let mut flat = 0usize;
            for k in (0..D).rev() {
                flat = flat * self.side[k] + c[k];
            }
            f(flat);
            let mut k = 0;
            loop {
                if k == D {
                    return;
                }
                if c[k] < to[k] {
                    c[k] += 1;
                    break;
                }
                c[k] = from[k];
                k += 1;
            }
        }
    }

    /// The items whose boxes touch the box `[a, b]`, each once, in increasing order.
    pub(crate) fn query(&self, a: [f64; D], b: [f64; D], out: &mut Vec<u32>) {
        out.clear();
        self.visit(a, b, &mut |c| out.extend_from_slice(&self.items[self.start[c]..self.start[c + 1]]));
        out.sort_unstable();
        out.dedup();
    }

    /// The size of one cell along its longest side.
    pub(crate) fn cell_size(&self) -> f64 {
        self.cell.iter().fold(0.0_f64, |m, &c| m.max(c))
    }
}

/// The barycentric coordinates of `p` in the flat triangle `t` (`None` for a degenerate one).
pub(crate) fn barycentric(t: [[f64; 2]; 3], p: [f64; 2]) -> Option<[f64; 3]> {
    let [a, b, c] = t;
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let l1 = ((p[0] - a[0]) * (c[1] - a[1]) - (p[1] - a[1]) * (c[0] - a[0])) / det;
    let l2 = ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / det;
    Some([1.0 - l1 - l2, l1, l2])
}

/// The parameter along the segment `a b` (clamped to it) of the point closest to `p`.
pub(crate) fn segment_parameter(p: P, a: P, b: P) -> f64 {
    let d = sub(b, a);
    let l = dot(d, d);
    if l > 0.0 { (dot(sub(p, a), d) / l).clamp(0.0, 1.0) } else { 0.0 }
}
