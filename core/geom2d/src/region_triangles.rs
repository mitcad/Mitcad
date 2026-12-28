// SPDX-License-Identifier: MIT
//! A flat region with many holes cut into triangles (mitcad#6759: a
//! perforated panel has thousands of them).
//!
//! Ear clipping as [`super::triangulate`] does it, with the corners an ear
//! could hold looked up in a grid instead of searched one by one: a corner
//! lies inside an ear only where the ring turns inwards, and a corner that
//! turns outwards once does so until it is clipped, so the grid is made
//! once. The holes are joined to the outer loop first, the rightmost one
//! first, each by a side there and back to a corner it sees (D. Eberly,
//! "Triangulation by Ear Clipping").
//!
//! Every triangle is made of the corners given and no other point, so the
//! triangles of a region share its boundary's sides.

use crate::geometry::{P2, cross, sub};

/// A corner of the ring being clipped.
#[derive(Clone, Copy)]
struct Node {
    /// Its point.
    at: u32,
    prev: u32,
    next: u32,
    alive: bool,
}

/// Twice the signed area of a triangle.
fn turn(a: P2, b: P2, c: P2) -> f64 {
    cross(sub(b, a), sub(c, a))
}

/// Twice the signed area of a ring.
fn doubled_area(points: &[P2], ring: &[u32]) -> f64 {
    let Some(&first) = ring.first() else {
        return 0.0;
    };
    // About its first point: far from the origin the products lose digits.
    let o = points[first as usize];
    (0..ring.len())
        .map(|i| {
            let a = sub(points[ring[i] as usize], o);
            let b = sub(points[ring[(i + 1) % ring.len()] as usize], o);
            cross(a, b)
        })
        .sum()
}

struct Ring<'a> {
    points: &'a [P2],
    nodes: Vec<Node>,
}

impl Ring<'_> {
    fn p(&self, node: u32) -> P2 {
        self.points[self.nodes[node as usize].at as usize]
    }
    fn prev(&self, node: u32) -> u32 {
        self.nodes[node as usize].prev
    }
    fn next(&self, node: u32) -> u32 {
        self.nodes[node as usize].next
    }

    /// Adds a closed ring of its own, in the order given; its nodes follow
    /// one another.
    fn add(&mut self, ring: impl Iterator<Item = u32>) -> Option<u32> {
        let first = self.nodes.len() as u32;
        for at in ring {
            let i = self.nodes.len() as u32;
            self.nodes.push(Node {
                at,
                prev: i.wrapping_sub(1),
                next: i + 1,
                alive: true,
            });
        }
        let last = (self.nodes.len() as u32).checked_sub(1)?;
        if last < first {
            return None;
        }
        self.nodes[first as usize].prev = last;
        self.nodes[last as usize].next = first;
        Some(first)
    }

    fn link(&mut self, a: u32, b: u32) {
        self.nodes[a as usize].next = b;
        self.nodes[b as usize].prev = a;
    }

    fn turns_in(&self, node: u32) -> bool {
        turn(
            self.p(self.prev(node)),
            self.p(node),
            self.p(self.next(node)),
        ) <= 0.0
    }

    /// Whether the direction from `node` to `q` starts inside the ring.
    fn sees(&self, node: u32, q: P2) -> bool {
        let (a, b, c) = (
            self.p(self.prev(node)),
            self.p(node),
            self.p(self.next(node)),
        );
        if turn(a, b, c) > 0.0 {
            turn(b, c, q) >= 0.0 && turn(a, b, q) >= 0.0
        } else {
            turn(b, c, q) > 0.0 || turn(a, b, q) > 0.0
        }
    }

    /// The corner of the ring at `start` a hole's rightmost point `m` sees:
    /// on the side the ray towards +x meets first, or a corner nearer to
    /// the ray that hides it.
    fn bridge(&self, start: u32, m: P2) -> Option<u32> {
        let mut nearest = f64::INFINITY;
        let mut found: Option<u32> = None;
        let mut node = start;
        loop {
            let next = self.next(node);
            let (a, b) = (self.p(node), self.p(next));
            // The region lies left of its sides: a side it meets leaving
            // the region runs upwards.
            if a[1] <= m[1] && m[1] <= b[1] && a[1] < b[1] {
                let x = a[0] + (m[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if x >= m[0] && x < nearest {
                    nearest = x;
                    found = Some(if a[0] > b[0] { node } else { next });
                }
            }
            node = next;
            if node == start {
                break;
            }
        }
        let candidate = found?;
        let (i, p) = ([nearest, m[1]], self.p(candidate));
        // Corners in the triangle of the point, the ray's foot and the
        // candidate hide it: the one at the smallest angle to the ray is
        // seen, the nearest of those.
        let mut best = candidate;
        let mut best_key = if self.sees(candidate, m) {
            key(m, p)
        } else {
            (f64::INFINITY, f64::INFINITY)
        };
        let mut node = start;
        loop {
            let q = self.p(node);
            if q[0] >= m[0]
                && in_closed_triangle(q, m, i, p)
                && (q != p || node != candidate)
                && self.sees(node, m)
                && (self.turns_in(node) || q == p)
            {
                let k = key(m, q);
                if k < best_key {
                    best_key = k;
                    best = node;
                }
            }
            node = self.next(node);
            if node == start {
                break;
            }
        }
        Some(best)
    }

    /// Joins the ring of `hole` (its node `m`) to the outer ring at
    /// `corner` by a side there and back.
    fn join(&mut self, corner: u32, m: u32) {
        let (c, h) = (self.nodes[corner as usize], self.nodes[m as usize]);
        let again = self.nodes.len() as u32;
        // corner -> m ... m's prev -> m' -> corner' -> corner's next.
        self.nodes.push(h);
        self.nodes.push(c);
        self.link(corner, m);
        self.link(h.prev, again);
        self.link(again, again + 1);
        self.link(again + 1, c.next);
    }
}

/// How a corner `q` seen from `m` ranks: by its angle to the +x ray, then
/// by its distance.
fn key(m: P2, q: P2) -> (f64, f64) {
    let d = sub(q, m);
    let steep = if d[0] > 0.0 {
        d[1].abs() / d[0]
    } else {
        f64::INFINITY
    };
    (steep, d[0].hypot(d[1]))
}

/// Whether `q` lies in the triangle or on its sides, whichever way it runs.
fn in_closed_triangle(q: P2, a: P2, b: P2, c: P2) -> bool {
    let (u, v, w) = (turn(a, b, q), turn(b, c, q), turn(c, a, q));
    (u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0)
}

/// The corners that turn inwards, by the cells of a grid they lie in.
struct Grid {
    min: P2,
    cell: P2,
    size: usize,
    cells: Vec<Vec<u32>>,
}

impl Grid {
    fn new(ring: &Ring<'_>) -> Self {
        let inward: Vec<u32> = (0..ring.nodes.len() as u32)
            .filter(|&n| ring.turns_in(n))
            .collect();
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for &n in &inward {
            let p = ring.p(n);
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let size = ((inward.len() as f64).sqrt().ceil() as usize).clamp(1, 1024);
        let mut grid = Self {
            min,
            cell: std::array::from_fn(|k| ((max[k] - min[k]) / size as f64).max(1e-300)),
            size,
            cells: vec![Vec::new(); size * size],
        };
        for n in inward {
            let [x, y] = grid.cell_of(ring.p(n));
            grid.cells[y * size + x].push(n);
        }
        grid
    }

    fn cell_of(&self, p: P2) -> [usize; 2] {
        // (A place left of the grid is its first cell, right of it its last.)
        std::array::from_fn(|k| {
            (((p[k] - self.min[k]) / self.cell[k]).max(0.0) as usize).min(self.size - 1)
        })
    }

    /// Whether a corner that still turns inwards lies in the triangle or on
    /// its sides, other than at its corners.
    fn holds(&self, ring: &Ring<'_>, a: P2, b: P2, c: P2) -> bool {
        let low = [a[0].min(b[0]).min(c[0]), a[1].min(b[1]).min(c[1])];
        let high = [a[0].max(b[0]).max(c[0]), a[1].max(b[1]).max(c[1])];
        let (from, to) = (self.cell_of(low), self.cell_of(high));
        (from[1]..=to[1]).any(|y| {
            (from[0]..=to[0]).any(|x| {
                self.cells[y * self.size + x].iter().any(|&n| {
                    let q = ring.p(n);
                    ring.nodes[n as usize].alive
                        && q != a
                        && q != b
                        && q != c
                        && turn(a, b, q) >= 0.0
                        && turn(b, c, q) >= 0.0
                        && turn(c, a, q) >= 0.0
                        && ring.turns_in(n)
                })
            })
        })
    }
}

/// Cuts the region of the loop `outer` without the loops `holes` (indices
/// into `points`, each loop either way round) into triangles that run
/// counter-clockwise. Loops of fewer than three corners are passed over.
/// A region whose loops cross gives what can be cut of it.
pub fn region_triangles(points: &[P2], outer: &[u32], holes: &[Vec<u32>]) -> Vec<[u32; 3]> {
    if outer.len() < 3 {
        return Vec::new();
    }
    let mut ring = Ring {
        points,
        nodes: Vec::with_capacity(outer.len() + holes.iter().map(|h| h.len() + 2).sum::<usize>()),
    };
    let start = if doubled_area(points, outer) > 0.0 {
        ring.add(outer.iter().copied())
    } else {
        ring.add(outer.iter().rev().copied())
    };
    let Some(start) = start else {
        return Vec::new();
    };
    // The holes by their rightmost corners, the rightmost hole first.
    let mut rightmost: Vec<u32> = Vec::with_capacity(holes.len());
    for hole in holes.iter().filter(|h| h.len() >= 3) {
        let first = if doubled_area(points, hole) < 0.0 {
            ring.add(hole.iter().copied())
        } else {
            ring.add(hole.iter().rev().copied())
        };
        let Some(first) = first else { continue };
        let last = ring.nodes.len() as u32;
        let right = (first..last).max_by(|&a, &b| {
            let (p, q) = (ring.p(a), ring.p(b));
            p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1]))
        });
        rightmost.extend(right);
    }
    rightmost.sort_by(|&a, &b| ring.p(b)[0].total_cmp(&ring.p(a)[0]));
    for m in rightmost {
        if let Some(corner) = ring.bridge(start, ring.p(m)) {
            ring.join(corner, m);
        } else {
            // A hole outside the region: none of its corners is clipped.
            let mut node = m;
            while ring.nodes[node as usize].alive {
                ring.nodes[node as usize].alive = false;
                node = ring.next(node);
            }
        }
    }
    clip(&mut ring, start)
}

fn clip(ring: &mut Ring<'_>, start: u32) -> Vec<[u32; 3]> {
    let grid = Grid::new(ring);
    let mut left = ring.nodes.iter().filter(|n| n.alive).count();
    let mut out = Vec::with_capacity(left);
    let mut node = start;
    // Corners looked at since the last one clipped; `forced`: a whole round
    // found no ear (loops that cross), so the next corner that turns
    // outwards goes whatever it holds.
    let mut looked = 0;
    let mut forced = false;
    while left > 2 {
        let (before, after) = (ring.prev(node), ring.next(node));
        let (a, b, c) = (ring.p(before), ring.p(node), ring.p(after));
        let doubled = turn(a, b, c);
        // A corner on the line between its neighbours, or a side there and
        // back, has no triangle.
        let flat = doubled == 0.0;
        if flat || (doubled > 0.0 && (forced || !grid.holds(ring, a, b, c))) {
            if !flat {
                out.push([before, node, after].map(|n| ring.nodes[n as usize].at));
            }
            ring.nodes[node as usize].alive = false;
            ring.link(before, after);
            left -= 1;
            looked = 0;
            forced = false;
            // The corner after the next one: triangles spread over the ring
            // instead of a fan from one corner.
            node = ring.next(after);
            continue;
        }
        node = after;
        looked += 1;
        if looked > left {
            if forced {
                break;
            }
            forced = true;
            looked = 0;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(points: &[P2], triangles: &[[u32; 3]]) -> f64 {
        triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| points[i as usize]);
                let doubled = turn(a, b, c);
                assert!(doubled > 0.0, "a triangle runs clockwise");
                doubled / 2.0
            })
            .sum()
    }

    fn square(points: &mut Vec<P2>, at: P2, half: f64) -> Vec<u32> {
        let first = points.len() as u32;
        for [x, y] in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] {
            points.push([at[0] + x * half, at[1] + y * half]);
        }
        (first..first + 4).collect()
    }

    #[test]
    fn a_region_with_holes_keeps_its_area() {
        let mut points = Vec::new();
        let outer = square(&mut points, [0.0, 0.0], 10.0);
        let holes = vec![
            square(&mut points, [-5.0, 0.0], 2.0),
            square(&mut points, [5.0, 0.0], 2.0),
            square(&mut points, [0.0, 5.0], 1.0),
        ];
        let triangles = region_triangles(&points, &outer, &holes);
        assert!((area(&points, &triangles) - (400.0 - 16.0 - 16.0 - 4.0)).abs() < 1e-9);
        // Whichever way round the loops are given.
        let turned: Vec<u32> = outer.iter().rev().copied().collect();
        let holes: Vec<Vec<u32>> = holes
            .iter()
            .map(|h| h.iter().rev().copied().collect())
            .collect();
        let triangles = region_triangles(&points, &turned, &holes);
        assert!((area(&points, &triangles) - 364.0).abs() < 1e-9);
    }

    #[test]
    fn a_ring_that_turns_in_is_cut_inside_only() {
        // A comb: teeth up from a back.
        let mut points: Vec<P2> = vec![[0.0, 0.0], [19.0, 0.0]];
        for k in (0..10).rev() {
            let x = 2.0 * f64::from(k);
            points.extend([[x + 1.0, 5.0], [x, 5.0]]);
            if k > 0 {
                points.extend([[x, 1.0], [x - 1.0, 1.0]]);
            }
        }
        let outer: Vec<u32> = (0..points.len() as u32).collect();
        let triangles = region_triangles(&points, &outer, &[]);
        assert!((area(&points, &triangles) - (19.0 + 10.0 * 4.0)).abs() < 1e-9);
    }

    /// A perforated panel: 40 x 40 round holes of 12 sides in rows, so that
    /// many corners lie on one line.
    #[test]
    fn a_perforated_panel_keeps_its_area() {
        let mut points = Vec::new();
        let outer = square(&mut points, [0.0, 0.0], 100.0);
        let mut holes = Vec::new();
        for i in 0..40 {
            for j in 0..40 {
                let first = points.len() as u32;
                for k in 0..12 {
                    let angle = std::f64::consts::TAU * f64::from(k) / 12.0;
                    points.push([
                        -97.5 + 5.0 * f64::from(i) + 1.5 * angle.cos(),
                        -97.5 + 5.0 * f64::from(j) + 1.5 * angle.sin(),
                    ]);
                }
                holes.push((first..first + 12).collect::<Vec<u32>>());
            }
        }
        let triangles = region_triangles(&points, &outer, &holes);
        // A regular 12-gon of circumradius r has the area 3 r².
        let expected = 40_000.0 - 1600.0 * 3.0 * 1.5 * 1.5;
        assert!((area(&points, &triangles) - expected).abs() < 1e-6);
    }
}
