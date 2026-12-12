// SPDX-License-Identifier: MIT
//! Sort by tool (PT3): operations grouped by their tool, so the program
//! changes tools fewer times, but never an operation moved ahead of one it
//! depends on. An operation depends on every earlier one that cuts where
//! it cuts with another tool (it may need what that one removed), on every
//! earlier one of its own tool (their order is kept), and on whatever the
//! caller adds (a rest machining's source). A fixed item stays where it is
//! and nothing moves past it.
//!
//! Where an operation cuts is its footprint: the cells of a grid over the
//! setup its cutting moves pass over, widened by the tool's radius (square
//! cells, so a little wider than the tool: two operations close together
//! are taken to overlap, never the other way round). Rapids are left out:
//! they travel above the stock.

use crate::toolpath::{Move, Toolpath};

/// The most cells along the grid's longer side.
const GRID: f64 = 400.0;
/// The smallest cell (mm).
const MIN_CELL: f64 = 0.25;

/// What one item cuts: its toolpaths, each with the radius of the tool
/// cutting it. None: not known (it overlaps every other item).
pub type Cuts<'a> = Option<Vec<(&'a Toolpath, f64)>>;

/// The points the cutting moves of a toolpath pass through, every `step`
/// or closer, each with its radius.
fn cut_points(path: &Toolpath, step: f64, out: &mut Vec<[f64; 2]>) {
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        let to = m.to();
        if let Some(from) = at {
            match *m {
                Move::Rapid { .. } => {}
                Move::Line { .. } => {
                    let length = (to[0] - from[0]).hypot(to[1] - from[1]);
                    let n = (length / step).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let t = k as f64 / n as f64;
                        out.push([
                            from[0] + t * (to[0] - from[0]),
                            from[1] + t * (to[1] - from[1]),
                        ]);
                    }
                }
                Move::Arc { center, ccw, .. } => {
                    let r = (from[0] - center[0]).hypot(from[1] - center[1]);
                    let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
                    let a1 = (to[1] - center[1]).atan2(to[0] - center[0]);
                    let tau = std::f64::consts::TAU;
                    let mut sweep = if ccw { a1 - a0 } else { a0 - a1 };
                    while sweep <= 1e-12 {
                        sweep += tau;
                    }
                    let sign = if ccw { 1.0 } else { -1.0 };
                    let n = (sweep * r / step).ceil().clamp(1.0, 100_000.0) as usize;
                    for k in 0..=n {
                        let a = a0 + sign * sweep * k as f64 / n as f64;
                        out.push([center[0] + r * a.cos(), center[1] + r * a.sin()]);
                    }
                }
            }
        } else if !matches!(m, Move::Rapid { .. }) {
            out.push([to[0], to[1]]);
        }
        at = Some(to);
    }
}

/// Widens `lo`..`hi` over the cutting moves of a toolpath (an arc: its
/// whole circle).
fn bound(path: &Toolpath, lo: &mut [f64; 2], hi: &mut [f64; 2]) {
    let mut at: Option<[f64; 3]> = None;
    let mut add = |p: [f64; 2]| {
        for a in 0..2 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    };
    for m in &path.moves {
        let to = m.to();
        match *m {
            Move::Rapid { .. } => {}
            Move::Line { .. } => {
                if let Some(from) = at {
                    add([from[0], from[1]]);
                }
                add([to[0], to[1]]);
            }
            Move::Arc { center, .. } => {
                let from = at.unwrap_or(to);
                let r = (from[0] - center[0]).hypot(from[1] - center[1]);
                add([center[0] - r, center[1] - r]);
                add([center[0] + r, center[1] + r]);
                add([to[0], to[1]]);
            }
        }
        at = Some(to);
    }
}

/// A footprint: one bit a grid cell.
struct Footprint {
    bits: Vec<u64>,
}

impl Footprint {
    fn overlaps(&self, other: &Footprint) -> bool {
        self.bits.iter().zip(&other.bits).any(|(a, b)| a & b != 0)
    }
}

/// Grows the marked cells by `k` cells each way (rows, then columns).
fn widen(cells: &mut [bool], width: usize, height: usize, k: usize) {
    let mut line: Vec<bool> = Vec::new();
    for y in 0..height {
        line.clear();
        line.extend_from_slice(&cells[y * width..(y + 1) * width]);
        grow_line(&line, k, |x, v| cells[y * width + x] = v);
    }
    for x in 0..width {
        line.clear();
        line.extend((0..height).map(|y| cells[y * width + x]));
        grow_line(&line, k, |y, v| cells[y * width + x] = v);
    }
}

/// Each place of `line` set when one within `k` of it is.
fn grow_line(line: &[bool], k: usize, mut set: impl FnMut(usize, bool)) {
    // The marked places so far, counted: any between i - k and i + k.
    let mut count = vec![0usize; line.len() + 1];
    for (i, v) in line.iter().enumerate() {
        count[i + 1] = count[i] + usize::from(*v);
    }
    for i in 0..line.len() {
        let lo = i.saturating_sub(k);
        let hi = (i + k + 1).min(line.len());
        set(i, count[hi] > count[lo]);
    }
}

/// Which items' footprints overlap: `[i][j]` for every pair (an item not
/// known overlaps every other; one that cuts nothing, none).
pub fn overlaps(items: &[Cuts<'_>]) -> Vec<Vec<bool>> {
    let n = items.len();
    // The grid: over every cutting point, wide enough for the largest tool.
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut widest: f64 = 0.0;
    for cuts in items.iter().flatten() {
        for (path, radius) in cuts {
            bound(path, &mut lo, &mut hi);
            widest = widest.max(radius.abs());
        }
    }
    let mut result = vec![vec![false; n]; n];
    let unknown = |i: usize| items[i].is_none();
    if !(lo[0].is_finite() && lo[1].is_finite()) {
        // Nothing cuts: only the items not known overlap.
        for (i, row) in result.iter_mut().enumerate() {
            for (j, hit) in row.iter_mut().enumerate() {
                *hit = i != j && (unknown(i) || unknown(j));
            }
        }
        return result;
    }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0);
    let cell = (span / GRID).max(MIN_CELL);
    let margin = widest + 2.0 * cell;
    let origin = [lo[0] - margin, lo[1] - margin];
    let width = ((hi[0] - lo[0] + 2.0 * margin) / cell).ceil() as usize + 1;
    let height = ((hi[1] - lo[1] + 2.0 * margin) / cell).ceil() as usize + 1;
    let words = (width * height).div_ceil(64);
    let footprints: Vec<Option<Footprint>> = items
        .iter()
        .map(|cuts| {
            let cuts = cuts.as_ref()?;
            let mut all = vec![false; width * height];
            let mut probe: Vec<[f64; 2]> = Vec::new();
            for (path, radius) in cuts {
                let mut cells = vec![false; width * height];
                probe.clear();
                cut_points(path, cell / 2.0, &mut probe);
                for p in &probe {
                    let x = ((p[0] - origin[0]) / cell).floor();
                    let y = ((p[1] - origin[1]) / cell).floor();
                    if x >= 0.0 && y >= 0.0 && (x as usize) < width && (y as usize) < height {
                        cells[y as usize * width + x as usize] = true;
                    }
                }
                let k = (radius.abs() / cell).ceil() as usize + 1;
                widen(&mut cells, width, height, k);
                for (a, b) in all.iter_mut().zip(&cells) {
                    *a |= *b;
                }
            }
            let mut bits = vec![0u64; words];
            for (i, v) in all.iter().enumerate() {
                if *v {
                    bits[i / 64] |= 1 << (i % 64);
                }
            }
            Some(Footprint { bits })
        })
        .collect();
    for i in 0..n {
        for j in (i + 1)..n {
            let hit = match (&footprints[i], &footprints[j]) {
                (Some(a), Some(b)) => a.overlaps(b),
                _ => true,
            };
            result[i][j] = hit;
            result[j][i] = hit;
        }
    }
    result
}

/// One item to sort: an operation, or a block kept together (a
/// pattern's operations).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SortItem {
    /// The tools it cuts with, in their order (none: it cuts nothing).
    pub tools: Vec<u32>,
    /// The earlier items it must stay after.
    pub needs: Vec<usize>,
    /// It stays where it is, and nothing moves past it.
    pub fixed: bool,
}

/// The dependencies of items cut in this order: each on every earlier one
/// sharing a tool with it or whose footprint overlaps its own.
pub fn dependencies(tools: &[Vec<u32>], overlap: &[Vec<bool>]) -> Vec<Vec<usize>> {
    (0..tools.len())
        .map(|j| {
            (0..j)
                .filter(|&i| overlap[i][j] || tools[i].iter().any(|t| tools[j].contains(t)))
                .collect()
        })
        .collect()
}

/// Why an item could not join the earlier items of its tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// It stays after this item (one it depends on).
    After(usize),
    /// A fixed item between them: this one (it, when the item is fixed).
    Fixed(usize),
}

/// A sort's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Sorted {
    /// The items' indices in their new order.
    pub order: Vec<usize>,
    /// The items starting a run of a tool used earlier already, with why
    /// they are not with it.
    pub kept: Vec<(usize, Kept)>,
}

/// Sorts the items by tool: each next item the earliest one free to go
/// (all it needs placed) that starts with the tool in the spindle, else
/// the earliest free one. Items between fixed ones sort among themselves.
pub fn by_tool(items: &[SortItem]) -> Sorted {
    let n = items.len();
    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut placed = vec![false; n];
    let mut current: Option<u32> = None;
    let mut start = 0;
    while start < n {
        let end = (start..n).find(|&i| items[i].fixed).unwrap_or(n);
        loop {
            let free = |i: usize| {
                !placed[i]
                    && items[i]
                        .needs
                        .iter()
                        .all(|&k| k >= i || placed[k] || k < start)
            };
            let same = (start..end).find(|&i| {
                free(i) && current.is_some() && items[i].tools.first() == current.as_ref()
            });
            let Some(next) = same.or_else(|| (start..end).find(|&i| free(i))) else {
                break;
            };
            placed[next] = true;
            order.push(next);
            if let Some(&last) = items[next].tools.last() {
                current = Some(last);
            }
        }
        // Needs pointing past an item (none from `dependencies`) are not
        // met: the rest in their own order.
        for (i, done) in placed.iter_mut().enumerate().take(end).skip(start) {
            if !*done {
                *done = true;
                order.push(i);
            }
        }
        if end < n {
            placed[end] = true;
            order.push(end);
            if let Some(&last) = items[end].tools.last() {
                current = Some(last);
            }
        }
        start = end + 1;
    }
    let kept = kept(items, &order);
    Sorted { order, kept }
}

/// The items of `order` that bring a tool back, each with why.
fn kept(items: &[SortItem], order: &[usize]) -> Vec<(usize, Kept)> {
    let mut kept = Vec::new();
    let mut used: Vec<u32> = Vec::new();
    let mut current: Option<u32> = None;
    for (at, &item) in order.iter().enumerate() {
        let first = items[item].tools.first().copied();
        if let Some(tool) = first
            && current != Some(tool)
            && used.contains(&tool)
        {
            // The last fixed item between this tool's previous use and
            // here, else the last item it needs placed before it.
            let before = &order[..at];
            let previous = before
                .iter()
                .rposition(|&o| items[o].tools.contains(&tool))
                .unwrap_or(0);
            let fixed = if items[item].fixed {
                Some(item)
            } else {
                before[previous..]
                    .iter()
                    .rev()
                    .copied()
                    .find(|&o| items[o].fixed)
            };
            let why = match fixed {
                Some(f) => Kept::Fixed(f),
                None => {
                    let after = before.iter().rev().copied().find(|o| {
                        items[item].needs.contains(o) && !items[*o].tools.contains(&tool)
                    });
                    match after {
                        Some(a) => Kept::After(a),
                        None => Kept::After(before[before.len() - 1]),
                    }
                }
            };
            kept.push((item, why));
        }
        for t in &items[item].tools {
            if !used.contains(t) {
                used.push(*t);
            }
        }
        if let Some(&last) = items[item].tools.last() {
            current = Some(last);
        }
    }
    kept
}

/// The tool changes of items cut in this order: each time the tool is not
/// the one before (the first tool counted).
pub fn tool_changes(items: &[SortItem], order: &[usize]) -> usize {
    let mut current: Option<u32> = None;
    let mut changes = 0;
    for &i in order {
        for &t in &items[i].tools {
            if current != Some(t) {
                changes += 1;
                current = Some(t);
            }
        }
    }
    changes
}
