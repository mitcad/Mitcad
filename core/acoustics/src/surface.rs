// SPDX-License-Identifier: MIT
//! Triangle surfaces: the box's outside, and the walls with their modes.

use std::collections::HashMap;

use crate::error::{AcousticsError, setup};
use crate::vector::{Vector, add, closest_on_triangle, cross, dot, length, scale, sub};

/// A surface of flat triangles whose normals `(b − a) × (c − a)` point into
/// the air it radiates to, out of the box.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    /// m.
    pub nodes: Vec<Vector>,
    pub triangles: Vec<[u32; 3]>,
    /// The group of each triangle: a cone, a port's mouth, a panel.
    pub groups: Vec<u32>,
}

impl Surface {
    /// The corners of a triangle.
    pub fn corners(&self, triangle: usize) -> [Vector; 3] {
        self.triangles[triangle].map(|node| self.nodes[node as usize])
    }

    /// The centroid of a triangle.
    pub fn centroid(&self, triangle: usize) -> Vector {
        let [a, b, c] = self.corners(triangle);
        scale(add(add(a, b), c), 1.0 / 3.0)
    }

    /// Twice the area times the unit normal of a triangle.
    pub fn cross(&self, triangle: usize) -> Vector {
        let [a, b, c] = self.corners(triangle);
        cross(sub(b, a), sub(c, a))
    }

    /// The area of the triangles of the given groups, m².
    pub fn area_of(&self, groups: &[u32]) -> f64 {
        (0..self.triangles.len())
            .filter(|t| groups.contains(&self.groups[*t]))
            .map(|t| 0.5 * length(self.cross(t)))
            .sum()
    }

    /// The volume inside, positive when the normals point out of it, m³.
    pub fn volume(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| {
                let [a, b, c] = self.corners(t);
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }

    /// The longest edge, m.
    pub fn longest_edge(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| {
                let [a, b, c] = self.corners(t);
                let edges = [sub(b, a), sub(c, b), sub(a, c)];
                edges.into_iter().map(length).fold(0.0, f64::max)
            })
            .fold(0.0, f64::max)
    }

    /// Whether it can be used: every index in range, a group for each
    /// triangle, no triangle without an area.
    pub fn check(&self) -> Result<(), AcousticsError> {
        if self.triangles.is_empty() {
            return setup("the loudspeaker has no outer surface");
        }
        if self.groups.len() != self.triangles.len() {
            return setup("the outer surface has a triangle without a group");
        }
        let nodes = self.nodes.len();
        if self
            .triangles
            .iter()
            .flatten()
            .any(|node| *node as usize >= nodes)
        {
            return setup("the outer surface has a triangle with a corner that is not there");
        }
        if self.nodes.iter().flatten().any(|v| !v.is_finite()) {
            return setup("the outer surface has a corner that is nowhere");
        }
        let longest = self.longest_edge();
        let flat = |t: usize| length(self.cross(t)) <= 1e-12 * longest * longest;
        if (0..self.triangles.len()).any(flat) {
            return setup("the outer surface has a triangle without an area");
        }
        Ok(())
    }

    /// The same surface with no edge longer than `longest`: every longer
    /// edge is halved, for both triangles beside it, until none is left. A
    /// triangle keeps about its shape, so give well-shaped ones.
    pub fn refined(&self, longest: f64) -> Self {
        let mut now = self.clone();
        for _ in 0..24 {
            match now.halved(longest) {
                Some(finer) => now = finer,
                None => break,
            }
        }
        now
    }

    /// One round of halving; none when no edge is too long.
    fn halved(&self, longest: f64) -> Option<Self> {
        let mut nodes = self.nodes.clone();
        let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
        for corners in &self.triangles {
            for side in 0..3 {
                let (a, b) = (corners[side], corners[(side + 1) % 3]);
                let (one, other) = (self.nodes[a as usize], self.nodes[b as usize]);
                if length(sub(one, other)) > longest {
                    middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        nodes.push(scale(add(one, other), 0.5));
                        nodes.len() as u32 - 1
                    });
                }
            }
        }
        if middles.is_empty() {
            return None;
        }
        let mut triangles = Vec::with_capacity(4 * self.triangles.len());
        let mut groups = Vec::with_capacity(4 * self.triangles.len());
        for (corners, group) in self.triangles.iter().zip(&self.groups) {
            let middle = |side: usize| {
                let (a, b) = (corners[side], corners[(side + 1) % 3]);
                middles.get(&(a.min(b), a.max(b))).copied()
            };
            let split = [middle(0), middle(1), middle(2)];
            let mut put = |triangle: [u32; 3]| {
                triangles.push(triangle);
                groups.push(*group);
            };
            match split {
                [None, None, None] => put(*corners),
                [Some(ab), Some(bc), Some(ca)] => {
                    let [a, b, c] = *corners;
                    put([a, ab, ca]);
                    put([ab, b, bc]);
                    put([ca, bc, c]);
                    put([ab, bc, ca]);
                }
                _ => {
                    // Turned so that the first side is halved, and the
                    // second too when two are.
                    let first = (0..3)
                        .find(|&side| {
                            split[side].is_some()
                                && (split[(side + 1) % 3].is_some()
                                    || split[(side + 2) % 3].is_none())
                        })
                        .unwrap_or(0);
                    let [a, b, c] = [0, 1, 2].map(|k| corners[(first + k) % 3]);
                    match (split[first], split[(first + 1) % 3]) {
                        (Some(ab), Some(bc)) => {
                            put([ab, b, bc]);
                            let place = |node: u32| nodes[node as usize];
                            // The rest is a four-sided piece: its shorter
                            // diagonal.
                            if length(sub(place(a), place(bc))) < length(sub(place(ab), place(c))) {
                                put([a, ab, bc]);
                                put([a, bc, c]);
                            } else {
                                put([a, ab, c]);
                                put([ab, bc, c]);
                            }
                        }
                        (Some(ab), None) => {
                            put([a, ab, c]);
                            put([ab, b, c]);
                        }
                        _ => put(*corners),
                    }
                }
            }
        }
        Some(Self {
            nodes,
            triangles,
            groups,
        })
    }
}

/// A mode of the walls, as the finite element solver gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallMode {
    /// Hz.
    pub frequency: f64,
    /// The modal mass that goes with the shape's scale, kg.
    pub mass: f64,
    /// The loss factor of the materials that bend in it.
    pub loss: f64,
    /// The displacement of each of the walls' nodes, in any scale.
    pub shape: Vec<Vector>,
}

/// The surfaces of the box's walls, inside and out, with their modes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Walls {
    /// m.
    pub nodes: Vec<Vector>,
    pub triangles: Vec<[u32; 3]>,
    pub modes: Vec<WallMode>,
}

impl Walls {
    pub(crate) fn check(&self) -> Result<(), AcousticsError> {
        let nodes = self.nodes.len();
        if self
            .triangles
            .iter()
            .flatten()
            .any(|node| *node as usize >= nodes)
        {
            return setup("the walls have a triangle with a corner that is not there");
        }
        for mode in &self.modes {
            if mode.shape.len() != nodes {
                return setup("a mode of the walls does not move all of them");
            }
            let good = [mode.frequency, mode.mass]
                .into_iter()
                .all(|v| v.is_finite() && v > 0.0);
            if !good || !(mode.loss.is_finite() && mode.loss >= 0.0) {
                return setup("a mode of the walls needs a frequency and a mass over zero");
            }
        }
        if !self.modes.is_empty() && self.triangles.is_empty() {
            return setup("the walls have modes and no surface");
        }
        Ok(())
    }
}

/// The place on a triangle nearest to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Nearest {
    pub(crate) triangle: usize,
    /// How much each corner counts there.
    pub(crate) weights: [f64; 3],
    pub(crate) distance: f64,
}

/// Finds the nearest triangle: a tree of boxes over them.
pub(crate) struct Finder<'a> {
    nodes: &'a [Vector],
    triangles: &'a [[u32; 3]],
    order: Vec<u32>,
    boxes: Vec<Branch>,
}

struct Branch {
    low: Vector,
    high: Vector,
    /// Its triangles in the order, when it is a leaf; else its two
    /// branches' places.
    first: usize,
    second: usize,
    leaf: bool,
}

const LEAF: usize = 8;

impl<'a> Finder<'a> {
    pub(crate) fn new(nodes: &'a [Vector], triangles: &'a [[u32; 3]]) -> Self {
        let mut finder = Self {
            nodes,
            triangles,
            order: (0..triangles.len() as u32).collect(),
            boxes: Vec::new(),
        };
        if !triangles.is_empty() {
            finder.build(0, triangles.len());
        }
        finder
    }

    fn corners(&self, triangle: u32) -> [Vector; 3] {
        self.triangles[triangle as usize].map(|node| self.nodes[node as usize])
    }

    fn build(&mut self, first: usize, end: usize) -> usize {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for triangle in &self.order[first..end] {
            for corner in self.corners(*triangle) {
                for axis in 0..3 {
                    low[axis] = low[axis].min(corner[axis]);
                    high[axis] = high[axis].max(corner[axis]);
                }
            }
        }
        let place = self.boxes.len();
        self.boxes.push(Branch {
            low,
            high,
            first,
            second: end,
            leaf: true,
        });
        if end - first > LEAF {
            let wide = sub(high, low);
            let axis = (0..3)
                .max_by(|a, b| wide[*a].total_cmp(&wide[*b]))
                .unwrap_or(0);
            let (nodes, triangles) = (self.nodes, self.triangles);
            let middle = |triangle: &u32| -> f64 {
                triangles[*triangle as usize]
                    .iter()
                    .map(|node| nodes[*node as usize][axis])
                    .sum()
            };
            let half = (end - first) / 2;
            self.order[first..end]
                .select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
            let one = self.build(first, first + half);
            let two = self.build(first + half, end);
            let branch = &mut self.boxes[place];
            (branch.first, branch.second, branch.leaf) = (one, two, false);
        }
        place
    }

    /// The square of the distance from a point to a box.
    fn away(&self, branch: usize, p: Vector) -> f64 {
        let branch = &self.boxes[branch];
        (0..3)
            .map(|axis| {
                let off = (branch.low[axis] - p[axis])
                    .max(p[axis] - branch.high[axis])
                    .max(0.0);
                off * off
            })
            .sum()
    }

    /// The triangle nearest to `p`; none of an empty surface.
    pub(crate) fn nearest(&self, p: Vector) -> Option<Nearest> {
        if self.boxes.is_empty() {
            return None;
        }
        let mut best: Option<Nearest> = None;
        let mut most = f64::INFINITY;
        let mut waiting = vec![(self.away(0, p), 0)];
        while let Some((away, place)) = waiting.pop() {
            if away >= most {
                continue;
            }
            let branch = &self.boxes[place];
            if !branch.leaf {
                let one = (self.away(branch.first, p), branch.first);
                let two = (self.away(branch.second, p), branch.second);
                // The nearer one is looked at first.
                if one.0 < two.0 {
                    waiting.extend([two, one]);
                } else {
                    waiting.extend([one, two]);
                }
                continue;
            }
            for triangle in &self.order[branch.first..branch.second] {
                let corners = self.corners(*triangle);
                let weights = closest_on_triangle(p, corners);
                let at = (0..3).fold([0.0; 3], |sum, k| add(sum, scale(corners[k], weights[k])));
                let off = sub(at, p);
                let square = dot(off, off);
                if square < most || best.is_none() {
                    most = square;
                    best = Some(Nearest {
                        triangle: *triangle as usize,
                        weights,
                        distance: square.sqrt(),
                    });
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of two triangles, refined: the area stays, no edge is
    /// longer than asked and every inner edge has two triangles.
    #[test]
    fn a_refined_surface_has_no_gap() {
        let square = Surface {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.7, 0.0],
                [0.0, 0.7, 0.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            groups: vec![4, 5],
        };
        for longest in [0.9, 0.5, 0.21, 0.1] {
            let fine = square.refined(longest);
            fine.check().expect("a good surface");
            assert!(fine.longest_edge() <= longest);
            assert!((fine.area_of(&[4]) - 0.35).abs() < 1e-12);
            assert!((fine.area_of(&[4, 5]) - 0.7).abs() < 1e-12);
            let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
            for t in &fine.triangles {
                for side in 0..3 {
                    let (a, b) = (t[side], t[(side + 1) % 3]);
                    *edges.entry((a.min(b), a.max(b))).or_default() += 1;
                }
            }
            for ((a, b), count) in edges {
                let (a, b) = (fine.nodes[a as usize], fine.nodes[b as usize]);
                let rim = (0..2).any(|axis| {
                    a[axis] == b[axis] && (a[axis] == 0.0 || a[axis] == square.nodes[2][axis])
                });
                assert_eq!(count, if rim { 1 } else { 2 });
            }
        }
    }

    #[test]
    fn the_nearest_triangle_is_found() {
        let surface = Surface {
            nodes: vec![[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.3], [0.0, 1.0, 0.3]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            groups: vec![0, 0],
        }
        .refined(0.08);
        let finder = Finder::new(&surface.nodes, &surface.triangles);
        for step in 0..60 {
            let t = f64::from(step) * 0.37;
            let p = [t.sin(), (1.3 * t).cos(), 0.5 * (0.7 * t).sin()];
            let found = finder.nearest(p).expect("a triangle");
            let least = (0..surface.triangles.len())
                .map(|t| {
                    let corners = surface.corners(t);
                    let w = closest_on_triangle(p, corners);
                    let at = (0..3).fold([0.0; 3], |sum, k| add(sum, scale(corners[k], w[k])));
                    length(sub(at, p))
                })
                .fold(f64::INFINITY, f64::min);
            assert!((found.distance - least).abs() < 1e-12);
        }
    }
}
