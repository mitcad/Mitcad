// SPDX-License-Identifier: MIT
//! Distances along the ground the tool's tip runs on, on the nodes of a
//! grid, and the lines of one distance.
//!
//! A front goes out from its seeds at one speed along the surface; each
//! node takes the time it is reached. The front crosses a triangle of
//! three neighbouring nodes, at their own heights, as a straight line, so
//! a front from a straight border stays straight whatever its direction
//! over the grid.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use super::P2;
use crate::ops::zlevel::Grid;

/// A node reached, the nearest first.
#[derive(Clone, Copy, PartialEq)]
struct Reached(f64, u32);

impl Eq for Reached {}

impl Ord for Reached {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

impl PartialOrd for Reached {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The steps to the eight nodes round one, in order round it.
const ROUND: [(isize, isize); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// The node a step from node `k`, none off the grid.
fn step(grid: &Grid, k: usize, (di, dj): (isize, isize)) -> Option<usize> {
    let (i, j) = ((k % grid.nx) as isize + di, (k / grid.nx) as isize + dj);
    (i >= 0 && j >= 0 && i < grid.nx as isize && j < grid.ny as isize)
        .then_some((j * grid.nx as isize + i) as usize)
}

/// How far the front has gone when it reaches a node, from two nodes beside
/// it (their places from it, and how far there); none when it does not come
/// from between them.
fn across(a: [f64; 3], b: [f64; 3], ta: f64, tb: f64) -> Option<f64> {
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let (aa, ab, bb) = (dot(a, a), dot(a, b), dot(b, b));
    let det = aa * bb - ab * ab;
    if det <= 1e-12 * aa * bb {
        return None;
    }
    let one = aa + bb - 2.0 * ab;
    let half = (bb - ab) * ta + (aa - ab) * tb;
    let rest = bb * ta * ta - 2.0 * ab * ta * tb + aa * tb * tb - det;
    let root = half * half - one * rest;
    if root < 0.0 {
        return None;
    }
    let t = (half + root.sqrt()) / one;
    // The front's way back lies between the two.
    let (da, db) = (t - ta, t - tb);
    (bb * da - ab * db >= 0.0 && aa * db - ab * da >= 0.0).then_some(t)
}

/// The ground the tip runs on: a grid and the height at each node.
#[derive(Clone, Copy)]
pub(super) struct Field<'a> {
    pub(super) grid: &'a Grid,
    pub(super) z: &'a [f64],
}

impl Field<'_> {
    /// From node `k` to node `n`.
    fn way(&self, k: usize, n: usize) -> [f64; 3] {
        let (p, q) = (self.at(k), self.at(n));
        [q[0] - p[0], q[1] - p[1], self.z[n] - self.z[k]]
    }

    pub(super) fn at(&self, k: usize) -> P2 {
        self.grid.node(k % self.grid.nx, k / self.grid.nx)
    }

    /// How far along the surface it is from the seeds (each a node and how
    /// far it already is there) to every node, going from node to node as
    /// `goes` allows and no farther than `most`; infinite beyond.
    pub(super) fn march(
        &self,
        seeds: &[(usize, f64)],
        most: f64,
        goes: impl Fn(usize, usize) -> bool,
    ) -> Vec<f64> {
        let grid = self.grid;
        let mut far = vec![f64::INFINITY; self.z.len()];
        let mut done = vec![false; self.z.len()];
        let mut heap = BinaryHeap::with_capacity(seeds.len());
        for &(k, d) in seeds {
            if d < far[k] {
                far[k] = d;
                heap.push(Reached(d, k as u32));
            }
        }
        while let Some(Reached(d, k)) = heap.pop() {
            let k = k as usize;
            if done[k] || d > far[k] {
                continue;
            }
            done[k] = true;
            for (turn, &to) in ROUND.iter().enumerate() {
                let Some(n) = step(grid, k, to) else { continue };
                if done[n] || !goes(k, n) {
                    continue;
                }
                let back = self.way(n, k);
                let mut best =
                    d + (back[0] * back[0] + back[1] * back[1] + back[2] * back[2]).sqrt();
                // The front may cross between this node and one beside both:
                // a corner step from the one, an axis step from the other.
                let beside: [usize; 2] = if turn % 2 == 0 {
                    [(turn + 2) % 8, (turn + 6) % 8]
                } else {
                    [(turn + 1) % 8, (turn + 7) % 8]
                };
                for side in beside {
                    let Some(m) = step(grid, k, ROUND[side]) else {
                        continue;
                    };
                    if far[m].is_finite()
                        && done[m]
                        && let Some(t) = across(back, self.way(n, m), d, far[m])
                    {
                        best = best.min(t);
                    }
                }
                if best < far[n] && best <= most {
                    far[n] = best;
                    heap.push(Reached(best, n as u32));
                }
            }
        }
        far
    }

    /// The seeds on both sides of a border between the nodes `inside` and
    /// the others: how far each node beside it is from it. `crosses` gives
    /// how far from the inner node towards the outer one the border is (0
    /// to 1), and how high the ground there: next to a wall it is not
    /// between those of the nodes.
    pub(super) fn border(
        &self,
        inside: impl Fn(usize) -> bool,
        crosses: impl Fn(usize, usize) -> (f64, f64),
    ) -> Border {
        let grid = self.grid;
        let mut out = Border::default();
        let mut near: BTreeMap<usize, (bool, f64)> = BTreeMap::new();
        let on: Vec<bool> = (0..self.z.len()).map(inside).collect();
        let cells = (0..on.len().saturating_sub(grid.nx)).filter(|k| k % grid.nx + 1 < grid.nx);
        for k in cells {
            // Round the cell, and where the border crosses its sides.
            let round = [k, k + 1, k + grid.nx + 1, k + grid.nx];
            if round.iter().all(|&c| on[c] == on[k]) {
                continue;
            }
            let places: Vec<(usize, usize, [f64; 3])> = (0..4)
                .map(|s| (round[s], round[(s + 1) % 4]))
                .filter(|&(p, q)| on[p] != on[q])
                .map(|(p, q)| {
                    let (p, q) = if on[p] { (p, q) } else { (q, p) };
                    let (t, z) = crosses(p, q);
                    out.at.insert((p, q), t);
                    let (a, b) = (self.at(p), self.at(q));
                    let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    (p, q, [at[0], at[1], z])
                })
                .collect();
            for c in round {
                let corner = self.at(c);
                let from = |&(_, _, p): &(usize, usize, [f64; 3])| {
                    [p[0] - corner[0], p[1] - corner[1], p[2] - self.z[c]]
                };
                // Two of them are the ends of one line, four of two: those
                // on the corner's own sides then.
                let ends: Vec<[f64; 3]> = places
                    .iter()
                    .filter(|&&(p, q, _)| places.len() == 2 || p == c || q == c)
                    .map(from)
                    .collect();
                let &[a, b] = ends.as_slice() else { continue };
                let d = to_line(a, b);
                let known = near.entry(c).or_insert((on[c], d));
                known.1 = known.1.min(d);
            }
        }
        for (k, (inner, d)) in near {
            if inner {
                out.inner.push((k, d));
            } else {
                out.outer.push((k, d));
            }
        }
        out
    }
}

/// How far the origin is from the line between two places.
fn to_line(a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let long: f64 = ab.iter().map(|v| v * v).sum();
    let on: f64 = -(0..3).map(|i| a[i] * ab[i]).sum::<f64>();
    let t = if long > 0.0 {
        (on / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (0..3)
        .map(|i| (a[i] + ab[i] * t).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// A border between nodes: how far each node beside it is from it, inside
/// and outside, and where it crosses from an inner node to an outer one.
#[derive(Default)]
pub(super) struct Border {
    pub(super) inner: Vec<(usize, f64)>,
    pub(super) outer: Vec<(usize, f64)>,
    pub(super) at: BTreeMap<(usize, usize), f64>,
}

/// A closed line round nodes above a value: its points in order, the nodes
/// above it on its left.
pub(super) type Loop = Vec<P2>;

/// The closed lines between the nodes `above` and the others, `crosses` how
/// far from the one above towards the other each line is (0 to 1); `middle`
/// says whether the middle of a cell with two opposite corners above is
/// above too (its corners given). The nodes on the grid's edge must not be
/// above.
pub(super) fn loops(
    grid: &Grid,
    cells: impl Iterator<Item = usize>,
    above: impl Fn(usize) -> bool,
    crosses: impl Fn(usize, usize) -> f64,
    middle: impl Fn([usize; 4]) -> bool,
) -> Vec<Loop> {
    // Each line's pieces from one of the grid's edges to the next; an edge
    // is its two nodes, the one above first.
    let mut next: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    for k in cells {
        // The cell's corners counter-clockwise from its lower left.
        let c = [k, k + 1, k + grid.nx + 1, k + grid.nx];
        let up = c.map(&above);
        let count = up.iter().filter(|u| **u).count();
        if count == 0 || count == 4 {
            continue;
        }
        // Going round the cell: where it comes up (from below to above) and
        // where it goes down.
        let mut ups = Vec::with_capacity(2);
        let mut downs = Vec::with_capacity(2);
        for i in 0..4 {
            let j = (i + 1) % 4;
            match (up[i], up[j]) {
                (false, true) => ups.push((i, (c[j], c[i]))),
                (true, false) => downs.push((i, (c[i], c[j]))),
                _ => {}
            }
        }
        // A line runs with the nodes above on its left: in where the round
        // goes down, out where it comes up... of the same corner, or of the
        // corners joined through the middle.
        let joined = ups.len() == 2 && middle(c);
        for &(i, from) in &ups {
            let after = |j: usize| (j + 4 - i) % 4;
            let to = if joined || ups.len() == 1 {
                // The last going down before this coming up.
                downs.iter().max_by_key(|(j, _)| after(*j))
            } else {
                // The first going down after it: round its own corner.
                downs.iter().min_by_key(|(j, _)| after(*j))
            };
            if let Some(&(_, to)) = to {
                next.insert(to, from);
            }
        }
    }
    let place = |(a, b): (usize, usize)| {
        let t = crosses(a, b).clamp(0.0, 1.0);
        let (p, q) = (
            grid.node(a % grid.nx, a / grid.nx),
            grid.node(b % grid.nx, b / grid.nx),
        );
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
    };
    let mut out = Vec::new();
    while let Some((&start, _)) = next.first_key_value() {
        let mut points = Vec::new();
        let mut at = start;
        while let Some(to) = next.remove(&at) {
            points.push(place(at));
            at = to;
        }
        if points.len() >= 3 && at == start {
            out.push(points);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(n: usize, h: f64) -> Grid {
        Grid {
            x0: 0.0,
            y0: 0.0,
            h,
            nx: n,
            ny: n,
        }
    }

    fn signed_area(points: &[P2]) -> f64 {
        (0..points.len())
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                (a[0] * b[1] - b[0] * a[1]) / 2.0
            })
            .sum()
    }

    /// From a straight border in any direction over a slope the distances
    /// are the true ones along the slope.
    #[test]
    fn a_straight_front_stays_straight_along_a_slope() {
        let g = grid(81, 0.25);
        for (turn, tilt) in [(0.0, 0.0), (20.0, 0.0), (33.0, 30.0), (45.0, 30.0)] {
            // The ground rises across the border.
            let (sin, cos) = f64::to_radians(turn).sin_cos();
            let rise = f64::to_radians(tilt).tan();
            let off = |k: usize| {
                let p = g.node(k % g.nx, k / g.nx);
                (p[0] - 3.0) * cos + (p[1] - 3.0) * sin
            };
            let n = g.nx * g.ny;
            let z: Vec<f64> = (0..n).map(|k| off(k) * rise).collect();
            let field = Field { grid: &g, z: &z };
            let border = field.border(|k| off(k) >= 0.0, |a, b| (off(a) / (off(a) - off(b)), 0.0));
            let far = field.march(&border.inner, 100.0, |_, n| off(n) >= 0.0);
            let along = 1.0 / f64::to_radians(tilt).cos();
            // Where the shortest way back stays on the grid.
            let lies = |k: usize| {
                let p = field.at(k);
                [p[0] - off(k) * cos, p[1] - off(k) * sin]
                    .iter()
                    .all(|v| (0.0..=20.0).contains(v))
            };
            for k in (0..n).filter(|&k| off(k) >= 0.0 && lies(k)) {
                let true_one = off(k) * along;
                assert!(
                    (far[k] - true_one).abs() < 0.02 + 0.005 * true_one,
                    "{turn} {tilt}: {} for {true_one}",
                    far[k]
                );
            }
        }
    }

    /// Round a point the distances are off by less than a hundredth of the
    /// way at any angle.
    #[test]
    fn a_round_front_stays_round() {
        let g = grid(161, 0.125);
        let z = vec![0.0; g.nx * g.ny];
        let field = Field { grid: &g, z: &z };
        let off = |k: usize| {
            let p = field.at(k);
            (p[0] - 10.0).hypot(p[1] - 10.0) - 2.0
        };
        let border = field.border(|k| off(k) >= 0.0, |a, b| (off(a) / (off(a) - off(b)), 0.0));
        let far = field.march(&border.inner, 100.0, |_, n| off(n) >= 0.0);
        for k in (0..z.len()).filter(|&k| off(k) > 0.5) {
            assert!(
                (far[k] - off(k)).abs() < 0.02 + 0.01 * off(k),
                "{} {}",
                far[k],
                off(k)
            );
        }
        // The line of one distance: a closed round one, the farther ground
        // on its left, so clockwise.
        let above = |k: usize| far[k].is_finite() && far[k] > 3.0;
        // (The far ground reaches the grid's edge: turned round.)
        let below = |k: usize| !above(k);
        let value = |k: usize| if far[k].is_finite() { far[k] } else { off(k) };
        let cells = (0..g.nx * (g.ny - 1)).filter(|k| k % g.nx + 1 < g.nx);
        let lines = loops(
            &g,
            cells,
            below,
            |a, b| (3.0 - value(a)) / (value(b) - value(a)),
            |_| false,
        );
        assert_eq!(lines.len(), 1);
        for p in &lines[0] {
            let r = (p[0] - 10.0).hypot(p[1] - 10.0);
            assert!((r - 5.0).abs() < 0.04, "{r}");
        }
        let area = signed_area(&lines[0]);
        assert!((area - std::f64::consts::PI * 25.0).abs() < 0.8, "{area}");
    }

    /// Two nodes above across a cell: apart, or joined through its middle.
    #[test]
    fn corners_across_a_cell_are_apart_or_joined() {
        let g = grid(4, 1.0);
        let up = |k: usize| k == 5 || k == 10;
        let cells = || (0..12).filter(|k| k % 4 < 3);
        let apart = loops(&g, cells(), up, |_, _| 0.4, |_| false);
        assert_eq!(apart.len(), 2);
        let joined = loops(&g, cells(), up, |_, _| 0.4, |_| true);
        assert_eq!(joined.len(), 1);
        for l in apart.iter().chain(&joined) {
            assert!(signed_area(l) > 0.0, "the nodes above on the left");
        }
    }
}
