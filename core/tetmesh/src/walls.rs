// SPDX-License-Identifier: MIT
//! How thick a body's wall is at a point of its surface, looked for only as
//! far as the answer matters (mitcad#5951, mitcad#5585).
//!
//! The sizing of thin walls' concave faces asks for the thickness at every
//! point of those faces. FieldCraft's `Tessellation::thickness` finds it at
//! every point of the surface, whatever the distance: the nearest triangle
//! that faces the point is searched among all nearer ones, and on a thick
//! body that is most of the surface for each of its points (a body of the
//! mesher's comparison has 17 028 points and twice as many triangles). Here
//! only the points asked for are looked at, and only within a reach.

use mitcad_vec3::{self as v3, Vec3};

use crate::reference::closest_on_triangle;

/// A triangle faces a point from across the wall when its normal points
/// back against the point's by more than 120° (its cosine), as FieldCraft
/// takes it.
const FACING: f64 = -0.5;

/// The most triangles in a leaf of the tree.
const LEAF: usize = 8;

/// A box of the tree with its triangles (`items[start..end]`) or its two
/// halves (`left`, `left + 1`).
#[derive(Clone, Copy, Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    start: usize,
    end: usize,
    left: Option<usize>,
}

/// A closed surface's triangles in a tree of their boxes.
pub(crate) struct Walls<'a> {
    points: &'a [Vec3],
    triangles: &'a [[u32; 3]],
    /// Each triangle's outward unit normal; none for one with no area.
    normals: Vec<Option<Vec3>>,
    /// Each point's outward unit normal, its triangles' weighted by area.
    at: Vec<Option<Vec3>>,
    nodes: Vec<Node>,
    items: Vec<u32>,
}

/// The squared distance from `p` to a box.
fn box_distance(p: Vec3, lo: Vec3, hi: Vec3) -> f64 {
    (0..3)
        .map(|k| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0).powi(2))
        .sum()
}

impl<'a> Walls<'a> {
    /// The triangles of a closed surface, counterclockwise seen from
    /// outside.
    pub fn new(points: &'a [Vec3], triangles: &'a [[u32; 3]]) -> Self {
        let point = |v: u32| points.get(v as usize).copied().unwrap_or_default();
        let mut normals = Vec::with_capacity(triangles.len());
        let mut sums = vec![[0.0; 3]; points.len()];
        let mut boxes = Vec::with_capacity(triangles.len());
        for tri in triangles {
            let [a, b, c] = tri.map(point);
            let n = v3::cross(v3::sub(b, a), v3::sub(c, a));
            normals.push(v3::unit(n));
            for &v in tri {
                if let Some(sum) = sums.get_mut(v as usize) {
                    *sum = v3::add(*sum, n);
                }
            }
            boxes.push((
                [0, 1, 2].map(|k| a[k].min(b[k]).min(c[k])),
                [0, 1, 2].map(|k| a[k].max(b[k]).max(c[k])),
            ));
        }
        let mut walls = Self {
            points,
            triangles,
            normals,
            at: sums.into_iter().map(v3::unit).collect(),
            nodes: Vec::new(),
            items: (0..triangles.len()).map(|t| t as u32).collect(),
        };
        walls.build(&boxes);
        walls
    }

    /// The tree: each box with more than [`LEAF`] triangles halved at the
    /// median of their middles along its longest side.
    fn build(&mut self, boxes: &[(Vec3, Vec3)]) {
        let node = |items: &[u32], start: usize, end: usize| {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for &t in &items[start..end] {
                let (a, b) = boxes[t as usize];
                for k in 0..3 {
                    lo[k] = lo[k].min(a[k]);
                    hi[k] = hi[k].max(b[k]);
                }
            }
            Node {
                lo,
                hi,
                start,
                end,
                left: None,
            }
        };
        self.nodes.push(node(&self.items, 0, self.items.len()));
        let mut next = 0;
        while next < self.nodes.len() {
            let Node {
                lo, hi, start, end, ..
            } = self.nodes[next];
            if end - start > LEAF {
                let side = |k: usize| hi[k] - lo[k];
                let axis = (1..3).fold(0, |best, k| if side(k) > side(best) { k } else { best });
                let middle = |t: u32| {
                    let (a, b) = boxes[t as usize];
                    a[axis] + b[axis]
                };
                let half = (end - start) / 2;
                self.items[start..end].select_nth_unstable_by(half, |&s, &t| {
                    middle(s).total_cmp(&middle(t)).then(s.cmp(&t))
                });
                self.nodes[next].left = Some(self.nodes.len());
                self.nodes.push(node(&self.items, start, start + half));
                self.nodes.push(node(&self.items, start + half, end));
            }
            next += 1;
        }
    }

    /// The distance from point `v` of the surface to the nearest triangle
    /// that faces it from across the solid, behind the surface there; none
    /// when there is none within `reach`.
    pub fn thickness(&self, v: u32, reach: f64) -> Option<f64> {
        let p = *self.points.get(v as usize)?;
        let out = (*self.at.get(v as usize)?)?;
        let mut best = reach * reach;
        let mut found = false;
        let mut open = vec![0usize];
        while let Some(n) = open.pop() {
            let node = self.nodes.get(n)?;
            if box_distance(p, node.lo, node.hi) > best {
                continue;
            }
            if let Some(left) = node.left {
                // The nearer half looked at first.
                let far = |i: usize| box_distance(p, self.nodes[i].lo, self.nodes[i].hi);
                if far(left) <= far(left + 1) {
                    open.extend([left + 1, left]);
                } else {
                    open.extend([left, left + 1]);
                }
                continue;
            }
            for &t in &self.items[node.start..node.end] {
                let tri = self.triangles[t as usize];
                if tri.contains(&v)
                    || !self.normals[t as usize].is_some_and(|m| v3::dot(m, out) < FACING)
                {
                    continue;
                }
                let [a, b, c] = tri.map(|w| self.points[w as usize]);
                let d = v3::sub(closest_on_triangle(p, a, b, c), p);
                let distance = v3::dot(d, d);
                if distance <= best && v3::dot(d, out) < 0.0 {
                    best = distance;
                    found = true;
                }
            }
        }
        found.then(|| best.sqrt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate 20 x 20 mm with a grid of `n` x `n` squares on its top at
    /// `h` and its bottom at 0, its rim left open (no point of it asked).
    fn plate(n: usize, h: f64) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut points = Vec::new();
        let mut triangles = Vec::new();
        for z in [0.0, h] {
            let base = points.len() as u32;
            for i in 0..=n {
                for j in 0..=n {
                    let at = |k: usize| 20.0 * k as f64 / n as f64;
                    points.push([at(i), at(j), z]);
                }
            }
            let id = |i: usize, j: usize| base + (i * (n + 1) + j) as u32;
            for i in 0..n {
                for j in 0..n {
                    let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
                    // Seen from above on the top, from below on the bottom.
                    if z > 0.0 {
                        triangles.extend([[a, b, c], [a, c, d]]);
                    } else {
                        triangles.extend([[a, c, b], [a, d, c]]);
                    }
                }
            }
        }
        (points, triangles)
    }

    #[test]
    fn a_walls_thickness_is_found_within_its_reach_only() {
        // 1.905 mm thick, 11 x 11 points a side.
        let (points, triangles) = plate(10, 1.905);
        let walls = Walls::new(&points, &triangles);
        for v in 0..points.len() as u32 {
            let t = walls.thickness(v, 5.0).expect("the other side");
            assert!((t - 1.905).abs() < 1e-12, "{v}: {t}");
            assert_eq!(walls.thickness(v, 1.9), None);
        }
        assert_eq!(walls.thickness(points.len() as u32, 5.0), None);
    }

    #[test]
    fn a_gap_in_front_of_a_wall_is_not_its_thickness() {
        // Two plates, the second 1 mm above the first: the first's top is
        // 1 mm from the second's bottom, which faces it across the gap, and
        // 3 mm from its own other side.
        let (mut points, mut triangles) = plate(4, 3.0);
        let (above, more) = plate(4, 3.0);
        let base = points.len() as u32;
        points.extend(above.iter().map(|p| [p[0], p[1], p[2] + 4.0]));
        triangles.extend(more.iter().map(|t| t.map(|v| v + base)));
        let walls = Walls::new(&points, &triangles);
        let top = 25 + 12;
        assert_eq!(points[top], [10.0, 10.0, 3.0]);
        let t = walls.thickness(top as u32, 10.0).expect("its other side");
        assert!((t - 3.0).abs() < 1e-12, "{t}");
    }
}
