// SPDX-License-Identifier: MIT
//! Which bodies the cells are too coarse for. The box around all bodies tells
//! nothing of a wire, a guard's bars or a small body beside a large one, whose
//! drag comes out far too high on a cell or two: a ball at a Reynolds number of
//! 20 by 30 to 75 % on 1.4 cells and by 27 % on 2, against Clift, Grace and
//! Weber's 2.69.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::cuts::extent;
use crate::problem::CELLS_ACROSS;

/// The cells a wall needs: a round bar in a channel (Schaefer and Turek, 1996)
/// is 1 % off on 4.9 cells and 10 % on 2.9.
const WALL: f64 = 5.0;
/// The share of a body's surface that may stand on thinner walls: edges and
/// small details change its drag little.
const SHARE: f64 = 0.05;
/// The most points looked from along a triangle's side.
const POINTS: usize = 6;

type Triangle = [Vec3; 3];

/// The first body less than [`CELLS_ACROSS`] cells of size `h` across its
/// middle dimension, or thinner than [`WALL`] cells over more than [`SHARE`] of
/// its surface.
pub(crate) fn unresolved(bodies: &[Vec<Triangle>], h: f64) -> Option<usize> {
    bodies.iter().position(|body| {
        middle(body) < CELLS_ACROSS.0 * h * (1.0 - 1e-9) || thin_share(body, WALL * h) > SHARE
    })
}

/// The middle side of the box around a body.
pub(crate) fn middle(body: &[Triangle]) -> f64 {
    let (low, high) = extent(body.iter().flatten().copied());
    let mut sides = [0, 1, 2].map(|d| high[d] - low[d]);
    sides.sort_by(f64::total_cmp);
    sides[1]
}

/// The share of a body's surface whose wall is thinner than `limit`: the way
/// straight in from the surface to where it leaves the body. The surfaces of
/// closed hollows do not count, as the air does not reach them.
pub(crate) fn thin_share(body: &[Triangle], limit: f64) -> f64 {
    narrow_share(&without_hollows(body, 1e-5 * limit), limit)
}

/// The share of a surface from which the way straight in, against its
/// triangles' normals, meets it again within `limit`.
pub(crate) fn narrow_share(outside: &[Triangle], limit: f64) -> f64 {
    let bins = Bins::of(outside, limit);
    let (mut thin, mut all) = (0.0, 0.0);
    for (own, [a, b, c]) in outside.iter().enumerate() {
        let (ab, ac) = (v3::sub(*b, *a), v3::sub(*c, *a));
        let normal = v3::cross(ab, ac);
        let Some(outward) = v3::unit(normal) else {
            continue;
        };
        let longest = v3::norm(ab).max(v3::norm(ac)).max(v3::distance(*b, *c));
        let points = ((longest / limit).ceil() as usize).clamp(1, POINTS);
        // The middles of the triangle's `points²` equal parts.
        let part = 0.5 * v3::norm(normal) / (points * points) as f64;
        let inward = v3::scale(outward, -limit);
        for i in 0..points {
            for j in 0..2 * (points - i) - 1 {
                let third = if j % 2 == 0 { 1.0 } else { 2.0 };
                let u = (i as f64 + third / 3.0) / points as f64;
                let v = ((j / 2) as f64 + third / 3.0) / points as f64;
                let from = v3::add_scaled(v3::add_scaled(*a, ab, u), ac, v);
                all += part;
                if bins.leaves(outside, own, from, inward) {
                    thin += part;
                }
            }
        }
    }
    if all > 0.0 { thin / all } else { 0.0 }
}

/// A body's surface without the closed pieces that bound a hollow inside it:
/// those whose triangles enclose a negative volume. Points nearer than `same`
/// are one.
fn without_hollows(body: &[Triangle], same: f64) -> Vec<Triangle> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..body.len()).collect();
    let mut first: HashMap<[i64; 3], usize> = HashMap::new();
    for (index, triangle) in body.iter().enumerate() {
        for p in triangle {
            let key = p.map(|v| (v / same).round() as i64);
            let other = *first.entry(key).or_insert(index);
            let (a, b) = (root(&mut parent, index), root(&mut parent, other));
            parent[a] = b;
        }
    }
    let roots: Vec<usize> = (0..body.len()).map(|i| root(&mut parent, i)).collect();
    // Each piece's volume about a point of its own.
    let mut volumes = vec![0.0; body.len()];
    for (triangle, piece) in body.iter().zip(&roots) {
        let about = body[*piece][0];
        let [a, b, c] = triangle.map(|p| v3::sub(p, about));
        volumes[*piece] += v3::dot(a, v3::cross(b, c)) / 6.0;
    }
    body.iter()
        .zip(&roots)
        .filter(|(_, piece)| volumes[**piece] >= 0.0)
        .map(|(triangle, _)| *triangle)
        .collect()
}

/// A body's triangles by where they lie, in cubes at least as large as the way
/// looked along.
struct Bins {
    low: Vec3,
    size: f64,
    within: HashMap<[i64; 3], Vec<u32>>,
}

impl Bins {
    /// The most cubes along the body.
    const ALONG: f64 = 48.0;

    fn of(triangles: &[Triangle], least: f64) -> Self {
        let (low, high) = extent(triangles.iter().flatten().copied());
        let longest = (0..3).fold(0.0, |m, d| f64::max(m, high[d] - low[d]));
        let mut bins = Self {
            low,
            size: least.max(longest / Self::ALONG),
            within: HashMap::new(),
        };
        for (index, triangle) in triangles.iter().enumerate() {
            let (from, to) = extent(triangle.iter().copied());
            for key in bins.keys(from, to) {
                bins.within.entry(key).or_default().push(index as u32);
            }
        }
        bins
    }

    /// The cubes a box touches.
    fn keys(&self, low: Vec3, high: Vec3) -> Vec<[i64; 3]> {
        let at = |p: Vec3| [0, 1, 2].map(|d| ((p[d] - self.low[d]) / self.size).floor() as i64);
        let (from, to) = (at(low), at(high));
        let mut keys = Vec::new();
        for x in from[0]..=to[0] {
            for y in from[1]..=to[1] {
                for z in from[2]..=to[2] {
                    keys.push([x, y, z]);
                }
            }
        }
        keys
    }

    /// Whether the way `along` from a point of triangle `own` leaves the body
    /// through another triangle.
    fn leaves(&self, triangles: &[Triangle], own: usize, from: Vec3, along: Vec3) -> bool {
        let to = v3::add(from, along);
        let (low, high) = extent([from, to].into_iter());
        self.keys(low, high).iter().any(|key| {
            self.within.get(key).is_some_and(|here| {
                here.iter().any(|index| {
                    let index = *index as usize;
                    index != own && goes_out(&triangles[index], from, along)
                })
            })
        })
    }
}

/// Whether the way `along` from a point goes out through a triangle.
fn goes_out([a, b, c]: &Triangle, from: Vec3, along: Vec3) -> bool {
    let (ab, ac) = (v3::sub(*b, *a), v3::sub(*c, *a));
    let normal = v3::cross(ab, ac);
    let slope = v3::dot(normal, along);
    if slope.is_nan() || slope <= 0.0 {
        return false;
    }
    let reach = v3::sub(from, *a);
    let share = -v3::dot(normal, reach) / slope;
    if !(1e-6..=1.0).contains(&share) {
        return false;
    }
    let at = v3::add_scaled(reach, along, share);
    // The triangle's coordinates of the point met.
    let over = 1.0 / v3::dot(normal, normal);
    let u = v3::dot(v3::cross(at, ac), normal) * over;
    let v = v3::dot(v3::cross(ab, at), normal) * over;
    u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9
}
